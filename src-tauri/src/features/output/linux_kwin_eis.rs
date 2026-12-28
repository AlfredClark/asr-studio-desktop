//! KDE `KWin` Wayland 文本注入：经 `KWin` 私有 EIS D-Bus 接口拿到 fd，
//! 以 libei Sender 身份发送 `ei_text.utf8` 文本。
//!
//! 仅 Linux 编译；KWin 6.8+ 且 libei 1.6+ 才会声明 `ei_text` 设备。
//! 连接/握手/等待设备有总超时，失败由 `features::output` 降级剪贴板；
//! 不记录用户文本内容。

use std::{
    io::ErrorKind,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, bail};
use reis::{
    PendingRequestResult, ei,
    event::{Device, DeviceCapability, EiEvent, EiEventConverter},
    handshake::{EiHandshaker, HandshakeResp},
};
use zbus::zvariant::OwnedFd as ZbusOwnedFd;

const KWIN_SERVICE: &str = "org.kde.KWin";
const KWIN_EIS_PATH: &str = "/org/kde/KWin/EIS/RemoteDesktop";
const KWIN_EIS_INTERFACE: &str = "org.kde.KWin.EIS.RemoteDesktop";
/// `connectToEIS` 的键盘 capability：KWin 同时声明 `ei_keyboard` 与 `ei_text`
const EIS_CAPABILITY_KEYBOARD: i32 = 1;
/// 单次输出总预算：覆盖 handshake 与等待 `ei_text` 设备 resume
const TOTAL_TIMEOUT: Duration = Duration::from_secs(3);
/// `ei_text.utf8` 单帧上限：协议 255 字节含结尾 NUL
const MAX_TEXT_CHUNK_BYTES: usize = 254;
/// flush 后短暂保留连接，给 `KWin` 处理 `stop_emulating` 的时间（原型验证值）
const SEND_SETTLE_DELAY: Duration = Duration::from_millis(300);
const EI_CLIENT_NAME: &str = "asr-studio";

/// 通过 `KWin` EIS 把文本注入当前焦点；调用方在 `spawn_blocking` 内执行。
pub(super) fn type_text(text: &str) -> anyhow::Result<()> {
    if text.is_empty() {
        return Ok(());
    }

    let deadline = Instant::now() + TOTAL_TIMEOUT;
    let session = zbus::blocking::Connection::session()
        .context("failed to connect session bus for kwin eis")?;
    let reply = session
        .call_method(
            Some(KWIN_SERVICE),
            KWIN_EIS_PATH,
            Some(KWIN_EIS_INTERFACE),
            "connectToEIS",
            &(EIS_CAPABILITY_KEYBOARD,),
        )
        .context("kwin eis connectToEIS is unavailable")?;
    let (fd, cookie): (ZbusOwnedFd, i32) = reply
        .body()
        .deserialize()
        .context("failed to decode kwin eis connectToEIS reply")?;
    let _guard = EisCookieGuard {
        session: &session,
        cookie,
    };

    let stream = UnixStream::from(OwnedFd::from(fd));
    let context = ei::Context::new(stream).context("failed to create kwin eis context")?;
    let handshake_resp = handshake(&context, deadline)?;
    let (device, text_iface, serial) = wait_for_text_device(&context, handshake_resp, deadline)?;
    send_text(&context, &device, &text_iface, serial, text)?;
    Ok(())
}

/// 每个连接都必须显式 disconnect；常驻进程不能依赖 D-Bus 连接断开回收 `KWin` context
struct EisCookieGuard<'a> {
    session: &'a zbus::blocking::Connection,
    cookie: i32,
}

impl Drop for EisCookieGuard<'_> {
    fn drop(&mut self) {
        let result = self.session.call_method(
            Some(KWIN_SERVICE),
            KWIN_EIS_PATH,
            Some(KWIN_EIS_INTERFACE),
            "disconnect",
            &(self.cookie,),
        );
        if let Err(err) = result {
            log::debug!("failed to disconnect kwin eis session: {err}");
        }
    }
}

fn handshake(context: &ei::Context, deadline: Instant) -> anyhow::Result<HandshakeResp> {
    let mut handshaker = EiHandshaker::new(EI_CLIENT_NAME, ei::handshake::ContextType::Sender);
    loop {
        wait_readable(context, deadline)?;
        read_context(context)?;
        while let Some(result) = context.pending_event() {
            let event = match result {
                PendingRequestResult::Request(event) => event,
                PendingRequestResult::ParseError(err) => {
                    bail!("failed to parse kwin eis handshake event: {err}");
                }
                PendingRequestResult::InvalidObject(id) => {
                    log::debug!("ignoring invalid kwin eis object during handshake: {id}");
                    continue;
                }
            };
            if let Some(resp) = handshaker
                .handle_event(event)
                .context("kwin eis handshake failed")?
            {
                return Ok(resp);
            }
        }
    }
}

fn wait_for_text_device(
    context: &ei::Context,
    handshake_resp: HandshakeResp,
    deadline: Instant,
) -> anyhow::Result<(Device, ei::Text, u32)> {
    let mut converter = EiEventConverter::new(context, handshake_resp);
    loop {
        let mut progressed = false;
        while let Some(result) = context.pending_event() {
            let event = match result {
                PendingRequestResult::Request(event) => event,
                PendingRequestResult::ParseError(err) => {
                    bail!("failed to parse kwin eis event: {err}");
                }
                PendingRequestResult::InvalidObject(id) => {
                    log::debug!("ignoring invalid kwin eis object: {id}");
                    continue;
                }
            };
            converter
                .handle_event(event)
                .context("kwin eis event handling failed")?;
            progressed = true;
        }
        while let Some(event) = converter.next_event() {
            progressed = true;
            if let Some(found) = handle_ei_event(context, event)? {
                return Ok(found);
            }
        }
        if progressed {
            continue;
        }
        wait_readable(context, deadline)?;
        read_context(context)?;
    }
}

fn handle_ei_event(
    context: &ei::Context,
    event: EiEvent,
) -> anyhow::Result<Option<(Device, ei::Text, u32)>> {
    match event {
        EiEvent::SeatAdded(seat) => {
            seat.seat
                .bind_capabilities(DeviceCapability::Keyboard | DeviceCapability::Text);
            flush_context(context)?;
        }
        EiEvent::DeviceResumed(resumed) => {
            if resumed.device.has_capability(DeviceCapability::Text) {
                let text_iface = resumed
                    .device
                    .interface::<ei::Text>()
                    .context("kwin eis text device missing ei_text interface")?;
                return Ok(Some((resumed.device, text_iface, resumed.serial)));
            }
        }
        EiEvent::Disconnected(disconnected) => {
            bail!("kwin eis disconnected: {:?}", disconnected.reason);
        }
        _ => {}
    }
    Ok(None)
}

fn send_text(
    context: &ei::Context,
    device: &Device,
    text_iface: &ei::Text,
    serial: u32,
    text: &str,
) -> anyhow::Result<()> {
    let chunks = chunk_text(text, MAX_TEXT_CHUNK_BYTES);
    let device_proxy = device.device();
    device_proxy.start_emulating(serial, 0);
    for (index, chunk) in chunks.iter().enumerate() {
        text_iface.utf8(chunk);
        device_proxy.frame(serial, monotonic_us());
        flush_context(context)?;
        if index + 1 < chunks.len() {
            thread::sleep(Duration::from_millis(20));
        }
    }
    device_proxy.stop_emulating(serial);
    flush_context(context)?;
    log::debug!(
        "kwin eis text injected ({} bytes, {} chunks)",
        text.len(),
        chunks.len()
    );
    // 提前关闭连接可能让 KWin 来不及消费 stop_emulating；保留原型验证过的短等待
    thread::sleep(SEND_SETTLE_DELAY);
    Ok(())
}

/// 按 UTF-8 字符边界切块；单块不超过 `max_bytes`，不拆开多字节字符
fn chunk_text(text: &str, max_bytes: usize) -> Vec<&str> {
    if text.is_empty() || max_bytes == 0 {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + max_bytes).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            // max_bytes 小于当前字符宽度时至少推进一个完整字符，避免死循环
            end = start
                + text[start..]
                    .chars()
                    .next()
                    .map_or(text.len() - start, char::len_utf8);
        }
        chunks.push(&text[start..end]);
        start = end;
    }
    chunks
}

fn wait_readable(context: &ei::Context, deadline: Instant) -> anyhow::Result<()> {
    loop {
        let now = Instant::now();
        if now >= deadline {
            bail!("kwin eis timed out waiting for event");
        }
        let remaining = deadline.saturating_duration_since(now);
        let timeout_ms = i32::try_from(remaining.as_millis()).unwrap_or(i32::MAX);
        let mut poll_fd = libc::pollfd {
            fd: context.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: pollfd 为栈上有效单元素，poll 只读该数组并在返回前写 revents
        let result = unsafe { libc::poll(std::ptr::addr_of_mut!(poll_fd), 1, timeout_ms) };
        if result < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(err).context("kwin eis poll failed");
        }
        if result == 0 {
            bail!("kwin eis timed out waiting for event");
        }
        return Ok(());
    }
}

fn read_context(context: &ei::Context) -> anyhow::Result<()> {
    match context.read() {
        Ok(_) => Ok(()),
        Err(err) if err.kind() == ErrorKind::WouldBlock => Ok(()),
        Err(err) => Err(err).context("failed to read kwin eis event"),
    }
}

fn flush_context(context: &ei::Context) -> anyhow::Result<()> {
    context
        .flush()
        .map_err(|err| anyhow::anyhow!("failed to flush kwin eis message: {err}"))
}

fn monotonic_us() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: ts 为栈上有效输出指针，clock_gettime 会写入合法 timespec
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut ts) } != 0 {
        return 0;
    }
    let secs = ts.tv_sec.max(0).unsigned_abs();
    let nanos = ts.tv_nsec.max(0).unsigned_abs();
    secs.saturating_mul(1_000_000).saturating_add(nanos / 1_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_text_splits_ascii_and_respects_max_bytes() {
        assert_eq!(chunk_text("abcdef", 2), vec!["ab", "cd", "ef"]);
        assert!(chunk_text("abcdef", 2).iter().all(|chunk| chunk.len() <= 2));
    }

    #[test]
    fn chunk_text_keeps_utf8_characters_whole() {
        let text = "这是一次较长的中文输入测试用来验证连续输入时不会丢字".repeat(4);
        let chunks = chunk_text(&text, MAX_TEXT_CHUNK_BYTES);
        assert_eq!(chunks.concat(), text);
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.len() <= MAX_TEXT_CHUNK_BYTES)
        );
        assert_eq!(
            chunks.iter().map(|chunk| chunk.len()).collect::<Vec<_>>(),
            vec![252, 60]
        );
    }

    #[test]
    fn chunk_text_handles_emoji_boundaries() {
        let text = "😀".repeat(100);
        let chunks = chunk_text(&text, MAX_TEXT_CHUNK_BYTES);
        assert_eq!(chunks.concat(), text);
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.len() <= MAX_TEXT_CHUNK_BYTES)
        );
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.chars().all(|ch| ch == '😀'))
        );
    }

    #[test]
    fn chunk_text_handles_empty_and_tiny_limit() {
        assert_eq!(chunk_text("", MAX_TEXT_CHUNK_BYTES), Vec::<&str>::new());
        assert_eq!(chunk_text("你好", 0), Vec::<&str>::new());
        assert_eq!(chunk_text("你好", 1), vec!["你", "好"]);
    }
}

//! 快捷键语音识别结果的输出：将文本投递到用户当前聚焦的位置。
//!
//! 三种方式按配置切换，失败自动降级（输入法失败落到剪贴板，粘贴失败保留剪贴板内容）；
//! 输出前先经 `focus` 预检：明确无可输入焦点时跳过注入、直写剪贴板，避免击键静默丢失；
//! 拿不准时按可输入假设放行。调用方据返回的实际通道与原因决定是否提示用户。

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::image::Image;

use crate::cores::foreground_io;

use super::focus::{FocusKind, check_focus};

#[cfg(target_os = "linux")]
mod linux_kwin_eis;

/// 实际投递通道：成功走配置项，降级走剪贴板
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OutputVia {
    /// 模拟输入法：Unicode 逐字注入
    Ime,
    /// 写入剪贴板
    Clipboard,
    /// 模拟粘贴：写剪贴板后发粘贴键
    Paste,
}

/// 输出原因：调用方据此区分提示文案
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OutputReason {
    /// 按配置通道成功投递（含剪贴板模式本身）
    AsConfigured,
    /// 空文本：未做任何事
    EmptyText,
    /// 注入击键失败，已降级剪贴板
    InjectionFallback,
    /// 预检明确无可输入焦点，未尝试注入、直写剪贴板
    NoEditableFocus,
}

/// 输出结果：实际通道 + 是否降级 + 降级原因
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct OutputReport {
    /// 实际投递通道
    pub via: OutputVia,
    /// 是否发生过降级（前端据此提示用户）
    pub fallback: bool,
    /// 降级或直投原因（前端据此区分文案）
    pub reason: OutputReason,
}

/// 剪贴板快照：恢复只支持文本与图片；文件列表 / HTML 等其它格式明确不可恢复
#[derive(Debug, Clone)]
pub enum ClipboardSnapshot {
    /// 纯文本
    Text(String),
    /// RGBA 图片（自有数据）
    Image(Image<'static>),
    /// 无法读取或不支持的格式
    Unavailable,
}

impl ClipboardSnapshot {
    /// 是否可在输出/抓取结束后恢复
    pub const fn is_restorable(&self) -> bool {
        !matches!(self, Self::Unavailable)
    }

    /// 文本快照内容（图片与不可用返回 `None`）
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Image(_) | Self::Unavailable => None,
        }
    }
}

/// 输出识别文本；空文本直接返回剪贴板通道，不做任何事。
/// 句末标点已在转写阶段剥离（记录与投递同口径），此处不再重复剥离。
///
/// 持有进程级前台输入锁：调用方必须在 `spawn_blocking` 内执行。
pub fn output_text(app: &tauri::AppHandle, text: &str) -> anyhow::Result<OutputReport> {
    let _guard = foreground_io::lock();
    output_text_unlocked(app, text)
}

/// 不加前台输入锁的输出实现：供已持锁的指令文本回放复用，禁止在未持锁的入口直接调用
pub fn output_text_unlocked(app: &tauri::AppHandle, text: &str) -> anyhow::Result<OutputReport> {
    use crate::cores::config::ShortcutOutput;

    if text.trim().is_empty() {
        return Ok(OutputReport {
            via: OutputVia::Clipboard,
            fallback: false,
            reason: OutputReason::EmptyText,
        });
    }
    if check_focus() == FocusKind::NonEditable {
        log::info!("no editable focus, skipping injection and keeping text in clipboard");
        write_clipboard(app, text)?;
        return Ok(OutputReport {
            via: OutputVia::Clipboard,
            fallback: true,
            reason: OutputReason::NoEditableFocus,
        });
    }
    let mode = crate::cores::config::load_config(app).shortcut_output;
    match mode {
        ShortcutOutput::Ime => match ime_type_text(text) {
            Ok(()) => Ok(OutputReport {
                via: OutputVia::Ime,
                fallback: false,
                reason: OutputReason::AsConfigured,
            }),
            Err(err) => {
                log::warn!("ime input failed, falling back to clipboard: {err:#}");
                write_clipboard(app, text)?;
                Ok(OutputReport {
                    via: OutputVia::Clipboard,
                    fallback: true,
                    reason: OutputReason::InjectionFallback,
                })
            }
        },
        ShortcutOutput::Clipboard => {
            write_clipboard(app, text)?;
            Ok(OutputReport {
                via: OutputVia::Clipboard,
                fallback: false,
                reason: OutputReason::AsConfigured,
            })
        }
        ShortcutOutput::Paste => {
            let config = crate::cores::config::load_config(app);
            let want_restore = config.shortcut_paste_restore;
            let paste_shortcut = config.shortcut_paste_shortcut;
            // 恢复模式先快照原剪贴板（文本或图片；其它格式记日志后放弃恢复，不阻断输出）
            let previous = if want_restore {
                snapshot_clipboard(app)
            } else {
                ClipboardSnapshot::Unavailable
            };
            write_clipboard(app, text)?;
            match paste_from_clipboard(paste_shortcut) {
                Ok(()) => {
                    // 恢复丢进后台线程：轮询等待约 500ms，串行会拖慢本次命令结算；
                    // 后台恢复同样持有前台输入锁，恢复失败只记日志，不翻转输出结论
                    if want_restore && previous.is_restorable() {
                        let handle = app.clone();
                        let pasted = text.to_owned();
                        std::thread::spawn(move || {
                            let _guard = foreground_io::lock();
                            restore_clipboard_if_unchanged(&handle, &pasted, &previous);
                        });
                    }
                    Ok(OutputReport {
                        via: OutputVia::Paste,
                        fallback: false,
                        reason: OutputReason::AsConfigured,
                    })
                }
                Err(err) => {
                    log::warn!("paste keystroke failed, text kept in clipboard: {err:#}");
                    Ok(OutputReport {
                        via: OutputVia::Clipboard,
                        fallback: true,
                        reason: OutputReason::InjectionFallback,
                    })
                }
            }
        }
    }
}

/// 写系统剪贴板文本；后端直写，不经前端
pub fn write_clipboard(app: &tauri::AppHandle, text: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    use tauri_plugin_clipboard_manager::ClipboardExt;

    app.clipboard()
        .write_text(text.to_owned())
        .context("failed to write clipboard")?;
    Ok(())
}

/// 读取剪贴板原始文本结果：保留错误信息供快照选择记录不支持格式
fn try_read_clipboard_text(app: &tauri::AppHandle) -> Result<String, String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;

    app.clipboard().read_text().map_err(|err| err.to_string())
}

/// 读系统剪贴板纯文本；非文本或读取失败返回 `None`（调用方放弃恢复，不阻断输出）
pub fn read_clipboard(app: &tauri::AppHandle) -> Option<String> {
    match try_read_clipboard_text(app) {
        Ok(previous) => Some(previous),
        Err(err) => {
            log::debug!("clipboard text unavailable: {err}");
            None
        }
    }
}

/// 纯快照选择：文本优先；文本读取失败时尝试图片；都失败即不可用并记录原因
fn select_clipboard_snapshot(
    text: Result<String, String>,
    read_image: impl FnOnce() -> Result<Image<'static>, String>,
) -> ClipboardSnapshot {
    match text {
        Ok(text) => ClipboardSnapshot::Text(text),
        Err(text_error) => match read_image() {
            Ok(image) => ClipboardSnapshot::Image(image),
            Err(image_error) => {
                log::info!(
                    "clipboard snapshot unavailable: only text and image restore are supported \
                     (file lists, HTML and other formats are not restored); \
                     text error: {text_error}; image error: {image_error}"
                );
                ClipboardSnapshot::Unavailable
            }
        },
    }
}

/// 快照当前剪贴板：支持文本与图片，其它格式记录日志后返回不可用
pub fn snapshot_clipboard(app: &tauri::AppHandle) -> ClipboardSnapshot {
    use tauri_plugin_clipboard_manager::ClipboardExt;

    let text = try_read_clipboard_text(app);
    select_clipboard_snapshot(text, || {
        app.clipboard()
            .read_image()
            .map(Image::to_owned)
            .map_err(|err| err.to_string())
    })
}

/// 写回剪贴板快照：文本 / 图片分别调用插件 API，不支持格式为空操作
pub fn restore_clipboard_snapshot(
    app: &tauri::AppHandle,
    snapshot: &ClipboardSnapshot,
) -> anyhow::Result<()> {
    use anyhow::Context;
    use tauri_plugin_clipboard_manager::ClipboardExt;

    match snapshot {
        ClipboardSnapshot::Text(text) => write_clipboard(app, text),
        ClipboardSnapshot::Image(image) => {
            app.clipboard()
                .write_image(image)
                .context("failed to restore clipboard image")?;
            Ok(())
        }
        ClipboardSnapshot::Unavailable => Ok(()),
    }
}

/// 是否写回快照的纯判定：不可用快照不恢复；原文本与本次输出相同无需写回；
/// 当前剪贴板仍是本次输出文本才恢复，用户中途复制即让路
pub fn should_restore_clipboard_snapshot(
    snapshot: &ClipboardSnapshot,
    pasted: &str,
    current_text: Option<&str>,
) -> bool {
    if !snapshot.is_restorable() {
        return false;
    }
    if snapshot.as_text() == Some(pasted) {
        return false;
    }
    current_text == Some(pasted)
}

/// 粘贴成功后按需恢复原剪贴板：轮询代替一次睡满（50ms×10，上限 500ms），
/// 用户中途复制即提前让路；500ms 内无人动剪贴板才写回；
/// 慢应用（Electron / 远程桌面）消费粘贴更久，宁可多等也不早覆盖；
/// 恢复失败只记日志，不翻转输出结论
fn restore_clipboard_if_unchanged(
    app: &tauri::AppHandle,
    pasted: &str,
    previous: &ClipboardSnapshot,
) {
    /// 恢复等待总时长：给目标应用留足消费粘贴的时间
    const RESTORE_WAIT_MS: u64 = 500;
    /// 轮询步长：用户复制即提前退出，不必每次都等满
    const RESTORE_POLL_MS: u64 = 50;

    let mut waited = 0_u64;
    while waited < RESTORE_WAIT_MS {
        std::thread::sleep(std::time::Duration::from_millis(RESTORE_POLL_MS));
        waited += RESTORE_POLL_MS;
        if read_clipboard(app).as_deref() != Some(pasted) {
            return;
        }
    }
    let current = read_clipboard(app);
    if !should_restore_clipboard_snapshot(previous, pasted, current.as_deref()) {
        return;
    }
    if let Err(err) = restore_clipboard_snapshot(app, previous) {
        log::warn!("failed to restore previous clipboard content: {err:#}");
    }
}

/// 剥掉一个句末命中标点：集合为空直接返回原文；转写后处理第一步调用，投递与记录同口径；纯函数，可单测
pub fn strip_trailing_punct<'a>(text: &'a str, set: &str) -> &'a str {
    if set.is_empty() {
        return text;
    }
    match text.chars().next_back() {
        Some(last) if set.contains(last) => &text[..text.len() - last.len_utf8()],
        _ => text,
    }
}

// 键盘模拟句柄缓存：`Enigo::new` 每次初始化约毫秒级，线程内复用；
// 调用方恒在 `spawn_blocking` 内执行，工作线程复用使缓存命中率高。
// 初始化失败即时返回错误走降级，不缓存半成品
// （`thread_local!` 展开不生成文档，刻意用普通注释而非 `///`）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
thread_local! {
    static ENIGO: std::cell::RefCell<Option<enigo::Enigo>> =
        const { std::cell::RefCell::new(None) };
}

/// 复用线程内句柄执行键盘操作；闭包内禁止嵌套调用（`RefCell` 会 panic）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn with_enigo<R>(
    task: impl FnOnce(&mut enigo::Enigo) -> anyhow::Result<R>,
) -> anyhow::Result<R> {
    use anyhow::Context;

    ENIGO.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(
                enigo::Enigo::new(&enigo::Settings::default())
                    .context("failed to init keyboard")?,
            );
        }
        let enigo = slot.as_mut().expect("enigo cached above");
        task(enigo)
    })
}

/// 模拟输入法：Linux Wayland 走 `KWin` EIS `ei_text`，其余桌面端走 enigo 逐字注入
#[cfg(target_os = "linux")]
fn ime_type_text(text: &str) -> anyhow::Result<()> {
    if crate::cores::system::is_wayland_session() {
        return linux_kwin_eis::type_text(text);
    }
    enigo_type_text(text)
}

/// 模拟输入法：非 Linux 桌面端走 enigo，移动端无此能力
#[cfg(all(
    not(target_os = "linux"),
    not(any(target_os = "android", target_os = "ios"))
))]
fn ime_type_text(text: &str) -> anyhow::Result<()> {
    enigo_type_text(text)
}

/// 模拟输入法；移动端无此能力，直接返回错误走降级
#[cfg(any(target_os = "android", target_os = "ios"))]
fn ime_type_text(_text: &str) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("ime input is not supported on mobile"))
}

/// enigo 逐字注入（Windows / macOS / Linux X11）：Unicode 逐字注入（等价于 demo 的 `SendInput` 做法）
///
/// 阻塞调用方线程约输入时长；调用方在 `spawn_blocking` 内执行，不占异步运行时。
/// macOS 需辅助功能权限；Linux Wayland 由 `KWin` EIS 分支处理，不走这里。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn enigo_type_text(text: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    use enigo::Keyboard;

    with_enigo(|enigo| {
        enigo.text(text).context("failed to type text")?;
        Ok(())
    })
}

/// 发粘贴键：先等剪贴板落定（150ms，与 demo 一致），再按住修饰键点按 V 后松开。
/// macOS 用 Command（`Meta`），其余桌面端用 Ctrl；`Ctrl+Shift+V` 多按住 `Shift`。
/// 键码用 `Unicode('v')` 而非物理键：非拉丁键盘布局下两者可能不等价，
/// 当前选择未经多布局真机验证，更改前需在目标布局实测。
/// macOS 修饰组合未经真机验证，改动此处后需在 Mac 上实测 `⌘V / ⇧⌘V`。
///
/// 阻塞调用方线程；调用方在 `spawn_blocking` 内执行，不占异步运行时。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn paste_from_clipboard(shortcut: crate::cores::config::PasteShortcut) -> anyhow::Result<()> {
    use anyhow::Context;
    use enigo::{Direction, Key, Keyboard};

    std::thread::sleep(std::time::Duration::from_millis(150));
    log::debug!("sending paste keystroke with shortcut: {shortcut:?}");
    with_enigo(|enigo| {
        #[cfg(target_os = "macos")]
        let modifier = Key::Meta;
        #[cfg(not(target_os = "macos"))]
        let modifier = Key::Control;
        enigo
            .key(modifier, Direction::Press)
            .context("failed to press paste modifier")?;
        let with_shift = shortcut == crate::cores::config::PasteShortcut::CtrlShiftV;
        if with_shift && let Err(err) = enigo.key(Key::Shift, Direction::Press) {
            let _ = enigo.key(modifier, Direction::Release);
            return Err(err).context("failed to press paste shift")?;
        }
        let clicked = enigo.key(Key::Unicode('v'), Direction::Click);
        if with_shift {
            let _ = enigo.key(Key::Shift, Direction::Release);
        }
        let _ = enigo.key(modifier, Direction::Release);
        clicked.context("failed to send paste keystroke")?;
        Ok(())
    })
}

/// 发复制键：抓取当前选中文本的前置动作，复制语义由目标应用完成；
/// macOS 用 Command（`Meta`），其余桌面端用 Ctrl。
///
/// 只发键不等落定：调用方随后轮询剪贴板判定是否确有选中（无变化即静默返回）。
/// 阻塞调用方线程；调用方在 `spawn_blocking` 内执行，不占异步运行时。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn send_copy_keystroke() -> anyhow::Result<()> {
    use anyhow::Context;
    use enigo::{Direction, Key, Keyboard};

    with_enigo(|enigo| {
        #[cfg(target_os = "macos")]
        let modifier = Key::Meta;
        #[cfg(not(target_os = "macos"))]
        let modifier = Key::Control;
        enigo
            .key(modifier, Direction::Press)
            .context("failed to press copy modifier")?;
        let clicked = enigo.key(Key::Unicode('c'), Direction::Click);
        let _ = enigo.key(modifier, Direction::Release);
        clicked.context("failed to send copy keystroke")?;
        Ok(())
    })
}

/// 发复制键；移动端无此能力，直接返回错误走静默（调用方返回空结果）
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn send_copy_keystroke() -> anyhow::Result<()> {
    Err(anyhow::anyhow!("copy keystroke is not supported on mobile"))
}

/// 发粘贴键；移动端无此能力，直接返回错误走降级
#[cfg(any(target_os = "android", target_os = "ios"))]
fn paste_from_clipboard(_shortcut: crate::cores::config::PasteShortcut) -> anyhow::Result<()> {
    Err(anyhow::anyhow!(
        "paste keystroke is not supported on mobile"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_via_round_trips_through_snake_case() {
        for via in [OutputVia::Ime, OutputVia::Clipboard, OutputVia::Paste] {
            let raw = serde_json::to_value(via).expect("output via serializes");
            let back: OutputVia = serde_json::from_value(raw).expect("output via deserializes");
            assert_eq!(back, via);
        }
        assert_eq!(
            serde_json::to_value(OutputVia::Ime).expect("serializes"),
            serde_json::json!("ime")
        );
    }

    #[test]
    fn output_reason_round_trips_through_snake_case() {
        for reason in [
            OutputReason::AsConfigured,
            OutputReason::EmptyText,
            OutputReason::InjectionFallback,
            OutputReason::NoEditableFocus,
        ] {
            let raw = serde_json::to_value(reason).expect("output reason serializes");
            let back: OutputReason =
                serde_json::from_value(raw).expect("output reason deserializes");
            assert_eq!(back, reason);
        }
        assert_eq!(
            serde_json::to_value(OutputReason::NoEditableFocus).expect("serializes"),
            serde_json::json!("no_editable_focus")
        );
    }

    #[test]
    fn strip_trailing_punct_removes_one_matched_ending() {
        assert_eq!(strip_trailing_punct("你好。", "，。！"), "你好");
        // 只剥一个：连缀标点留其余
        assert_eq!(strip_trailing_punct("你好？！", "？！"), "你好？");
        // 未命中与空集合不动原文
        assert_eq!(strip_trailing_punct("你好", "，。！"), "你好");
        assert_eq!(strip_trailing_punct("你好。", ""), "你好。");
        assert_eq!(strip_trailing_punct("", "，。！"), "");
    }

    fn image_snapshot() -> ClipboardSnapshot {
        ClipboardSnapshot::Image(Image::new_owned(vec![255, 0, 0, 255], 1, 1))
    }

    #[test]
    fn snapshot_selection_prefers_text_then_image_then_unavailable() {
        let image = || Ok(Image::new_owned(vec![1, 2, 3, 4], 1, 1));
        let text = select_clipboard_snapshot(Ok("文本".to_owned()), image);
        assert!(matches!(text, ClipboardSnapshot::Text(ref value) if value == "文本"));

        let image_snapshot = select_clipboard_snapshot(Err("no text".to_owned()), image);
        assert!(matches!(image_snapshot, ClipboardSnapshot::Image(_)));

        let unavailable =
            select_clipboard_snapshot(Err("no text".to_owned()), || Err("no image".to_owned()));
        assert!(matches!(unavailable, ClipboardSnapshot::Unavailable));
    }

    #[test]
    fn restore_decision_covers_text_image_and_overwrite() {
        let previous_text = ClipboardSnapshot::Text("原来的剪贴板".to_owned());
        assert!(should_restore_clipboard_snapshot(
            &previous_text,
            "识别文本",
            Some("识别文本")
        ));
        // 原内容与本次相同：无需写回
        assert!(!should_restore_clipboard_snapshot(
            &ClipboardSnapshot::Text("识别文本".to_owned()),
            "识别文本",
            Some("识别文本")
        ));
        // 原剪贴板是图片：未被用户覆盖时恢复图片
        assert!(should_restore_clipboard_snapshot(
            &image_snapshot(),
            "识别文本",
            Some("识别文本")
        ));
        // 用户中途复制了新内容：让路不覆盖（图片快照同样）
        assert!(!should_restore_clipboard_snapshot(
            &image_snapshot(),
            "识别文本",
            Some("用户新复制")
        ));
        // 剪贴板不可读 / 原快照不可用：放弃恢复
        assert!(!should_restore_clipboard_snapshot(
            &previous_text,
            "识别文本",
            None
        ));
        assert!(!should_restore_clipboard_snapshot(
            &ClipboardSnapshot::Unavailable,
            "识别文本",
            Some("识别文本")
        ));
    }
}

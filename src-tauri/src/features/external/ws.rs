//! 外部服务 WebSocket 转写：线协议收发、阶段超时、取消与结果解析。
//!
//! 与服务端约定的线协议见官方离线 websocket 文档（首帧 8 字节头 + 后续音频帧）：
//! 前 4 字节小端为采样率，后 4 字节小端为音频总字节数，之后为 `f32` 小端采样；
//! 服务端回一个文本帧（空结果回单个空格），客户端以 `"Done"` 结束本连接。

use anyhow::Context;
use futures_util::{SinkExt, StreamExt};

/// 外部服务 WebSocket 建连超时秒：握手挂起时按阶段超时，不拖住整次转写
pub(super) const CONNECT_TIMEOUT_SECS: u64 = 5;
/// 外部服务 WebSocket 单帧发送超时秒
const SEND_TIMEOUT_SECS: u64 = 30;
/// 外部服务 WebSocket 等待结果帧超时秒：覆盖推理等待，避免连接挂死占住忙位
const RESULT_TIMEOUT_SECS: u64 = 300;
/// 取消 / 失败时关闭 WebSocket 的等待上限毫秒
pub(super) const CLOSE_TIMEOUT_MS: u64 = 500;
/// 外部转写取消 / 超时收尾时等待网络任务退出的上限毫秒
pub const TASK_EXIT_TIMEOUT_MS: u64 = 2000;
/// 外部网络阶段错误消息：取消与超时统一口径，便于日志与测试识别
const EXTERNAL_CANCELLED_MESSAGE: &str = "external transcription cancelled";
/// 单个 `ws` 音频帧上限字节：超长音频分片发送，服务端按首帧声明的总字节数拼包
const WS_CHUNK_BYTES: usize = 32 * 1024;

/// 外部解码结果：文本 + 音频时长 + 推理耗时；调用方（`asr`）再套后处理链
pub struct ExternalDecode {
    /// 识别文本（句末空格已清，空音频为空串，不算失败）
    pub text: String,
    /// 音频时长秒（展示用）
    pub audio_sec: f64,
    /// 推理耗时毫秒（含本机回环往返）
    pub infer_ms: u32,
}

/// 各阶段网络超时：生产使用默认常量，单测可注入短超时快速验证
#[derive(Debug, Clone, Copy)]
struct TransferTimeouts {
    connect: std::time::Duration,
    send: std::time::Duration,
    result: std::time::Duration,
}

impl Default for TransferTimeouts {
    fn default() -> Self {
        Self {
            connect: std::time::Duration::from_secs(CONNECT_TIMEOUT_SECS),
            send: std::time::Duration::from_secs(SEND_TIMEOUT_SECS),
            result: std::time::Duration::from_secs(RESULT_TIMEOUT_SECS),
        }
    }
}

/// 阶段超时常量编译期校验
const _: () = {
    assert!(CONNECT_TIMEOUT_SECS > 0);
    assert!(SEND_TIMEOUT_SECS > 0);
    assert!(RESULT_TIMEOUT_SECS > 0);
    assert!(CLOSE_TIMEOUT_MS > 0);
    assert!(TASK_EXIT_TIMEOUT_MS > 0);
};

/// 经指定 WebSocket 端点转写单个音频文件：读 `wav` → 按线协议分片发送 → 取回文本；
///
/// 采样率由服务端自行适配（与内嵌识别器同口径，无需客户端重采样）；
/// 空结果按空字符串返回，不算失败
async fn decode_file_with(
    endpoint: &str,
    path: &std::path::Path,
    timeouts: TransferTimeouts,
    cancel: tokio::sync::watch::Receiver<bool>,
) -> anyhow::Result<ExternalDecode> {
    // 音频先转自有数据再跨 `await`：`Wave` 底层是裸指针、非 `Send`，不能进 `spawn` 的任务
    let (sample_rate, samples) = read_wav_samples(path)?;
    let payload: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    let total = i32::try_from(payload.len()).context("audio file too large for server")?;
    let started = std::time::Instant::now();
    let text =
        send_and_receive_with(endpoint, sample_rate, &payload, total, timeouts, cancel).await?;
    let infer_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    // 音频时长只用于展示，超长音频的尾数精度可接受
    #[allow(clippy::cast_precision_loss)]
    let audio_sec = samples.len() as f64 / f64::from(sample_rate);
    Ok(ExternalDecode {
        text,
        audio_sec: (audio_sec * 100.0).round() / 100.0,
        infer_ms: u32::try_from(infer_ms).unwrap_or(u32::MAX),
    })
}

/// 可取消的外部转写入口：取消信号到达时通知网络任务关闭 WebSocket 并提前退出
pub async fn decode_file_cancellable(
    endpoint: &str,
    path: &std::path::Path,
    cancel: tokio::sync::watch::Receiver<bool>,
) -> anyhow::Result<ExternalDecode> {
    decode_file_with(endpoint, path, TransferTimeouts::default(), cancel).await
}

/// 读 `wav` 为自有采样：采样率 + `f32` 单声道采样（服务端按采样率自行适配）
fn read_wav_samples(path: &std::path::Path) -> anyhow::Result<(i32, Vec<f32>)> {
    let wave =
        sherpa_onnx::Wave::read(&path.to_string_lossy()).context("failed to read wav file")?;
    Ok((wave.sample_rate(), wave.samples().to_vec()))
}

/// 从服务端回执提文本：C++ 服务端回 JSON 包（`text`/`timestamps`/`tokens`…），
/// 空结果的 `text` 为空串；非 JSON 回执按原文返回，单空格按空处理
fn extract_text(reply: &str) -> String {
    let trimmed = reply.trim();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed)
        && let Some(text) = value.get("text").and_then(serde_json::Value::as_str)
    {
        return text.trim().to_owned();
    }
    trimmed.to_owned()
}

/// 等待取消信号置位：已置位立即返回；发送端丢失也按取消处理，避免网络任务永久挂起
async fn wait_cancelled(cancel: &mut tokio::sync::watch::Receiver<bool>) {
    loop {
        if *cancel.borrow() {
            return;
        }
        if cancel.changed().await.is_err() {
            return;
        }
    }
}

/// 在取消信号与阶段超时约束下等待单个异步网络操作
async fn await_phase<T>(
    cancel: &mut tokio::sync::watch::Receiver<bool>,
    timeout: std::time::Duration,
    timeout_message: &'static str,
    future: impl std::future::Future<Output = T>,
) -> anyhow::Result<T> {
    if *cancel.borrow() {
        anyhow::bail!(EXTERNAL_CANCELLED_MESSAGE);
    }
    tokio::select! {
        biased;
        () = wait_cancelled(cancel) => anyhow::bail!(EXTERNAL_CANCELLED_MESSAGE),
        result = tokio::time::timeout(timeout, future) => result
            .map_err(|_| anyhow::anyhow!("{timeout_message}")),
    }
}

/// 一次问答：建连 → 发首帧（采样率 + 总字节数 + 首片音频）→ 分片发剩余 → 收文本 → 发 `Done` 关连。
/// 各阶段独立超时；取消 / 超时 / 失败都会关闭 WebSocket，避免连接与任务残留。
async fn send_and_receive_with(
    endpoint: &str,
    sample_rate: i32,
    payload: &[u8],
    total: i32,
    timeouts: TransferTimeouts,
    mut cancel: tokio::sync::watch::Receiver<bool>,
) -> anyhow::Result<String> {
    use tokio_tungstenite::tungstenite::Message;

    let (mut ws, _) = await_phase(
        &mut cancel,
        timeouts.connect,
        "timed out connecting to external server",
        tokio_tungstenite::connect_async(endpoint),
    )
    .await
    .context("failed to connect to external server")??;

    let mut first = Vec::with_capacity(8 + payload.len().min(WS_CHUNK_BYTES));
    first.extend_from_slice(&sample_rate.to_le_bytes());
    first.extend_from_slice(&total.to_le_bytes());
    let (head, tail) = payload.split_at(payload.len().min(WS_CHUNK_BYTES));
    first.extend_from_slice(head);

    let exchange = async {
        await_phase(
            &mut cancel,
            timeouts.send,
            "timed out sending audio header to external server",
            ws.send(Message::Binary(first.into())),
        )
        .await
        .context("failed to send audio header")??;
        for chunk in tail.chunks(WS_CHUNK_BYTES) {
            await_phase(
                &mut cancel,
                timeouts.send,
                "timed out sending audio chunk to external server",
                ws.send(Message::Binary(chunk.to_vec().into())),
            )
            .await
            .context("failed to send audio chunk")??;
        }
        let deadline = tokio::time::Instant::now() + timeouts.result;
        let text = loop {
            let next = tokio::select! {
                biased;
                () = wait_cancelled(&mut cancel) => anyhow::bail!(EXTERNAL_CANCELLED_MESSAGE),
                result = tokio::time::timeout_at(deadline, ws.next()) => result
                    .map_err(|_| anyhow::anyhow!("timed out waiting for external server result")),
            };
            let next = next?;
            let message = next.context("server closed connection without result")??;
            match message {
                Message::Text(reply) => break extract_text(&reply),
                Message::Close(_) => anyhow::bail!("server closed connection without result"),
                _ => {}
            }
        };
        Ok::<String, anyhow::Error>(text)
    }
    .await;

    let close_timeout = std::time::Duration::from_millis(CLOSE_TIMEOUT_MS);
    match exchange {
        Ok(text) => {
            let _ = tokio::time::timeout(close_timeout, async {
                let _ = ws.send(Message::Text("Done".into())).await;
                let _ = ws.close(None).await;
            })
            .await;
            Ok(text)
        }
        Err(err) => {
            let _ = tokio::time::timeout(close_timeout, ws.close(None)).await;
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_text_handles_json_envelope_and_plain_replies() {
        assert_eq!(
            extract_text(r#"{"text": "你好世界", "tokens": ["你"]}"#),
            "你好世界"
        );
        assert_eq!(extract_text(r#"{"text": "  开饭  "}"#), "开饭");
        assert_eq!(extract_text(r#"{"text": ""}"#), "");
        assert_eq!(extract_text(" "), "");
        assert_eq!(extract_text("plain text"), "plain text");
        assert_eq!(extract_text(r#"{"no_text": 1}"#), r#"{"no_text": 1}"#);
    }

    async fn bind_mock_server() -> (tokio::net::TcpListener, String) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock ws server");
        let port = listener.local_addr().expect("mock addr").port();
        (listener, format!("ws://127.0.0.1:{port}"))
    }

    fn short_timeouts() -> TransferTimeouts {
        TransferTimeouts {
            connect: std::time::Duration::from_millis(80),
            send: std::time::Duration::from_millis(80),
            result: std::time::Duration::from_millis(80),
        }
    }

    #[tokio::test]
    async fn handshake_hang_hits_connect_timeout() {
        // 仅监听不应答握手：TCP 可能连上，但 WebSocket 握手永远挂起，客户端必须按阶段超时
        let (_listener, endpoint) = bind_mock_server().await;
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let started = std::time::Instant::now();
        let result = send_and_receive_with(&endpoint, 16_000, &[0; 8], 8, short_timeouts(), rx)
            .await
            .expect_err("handshake hang must fail");
        assert!(
            format!("{result:#}").contains("timed out connecting"),
            "unexpected error: {result:#}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[tokio::test]
    async fn result_hang_hits_result_timeout() {
        let (listener, endpoint) = bind_mock_server().await;
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept client");
            let mut ws = tokio_tungstenite::accept_async(stream)
                .await
                .expect("ws handshake");
            let _ = ws.next().await;
            // 不返回文本结果，模拟推理挂起
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        });
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let started = std::time::Instant::now();
        let result = send_and_receive_with(&endpoint, 16_000, &[0; 8], 8, short_timeouts(), rx)
            .await
            .expect_err("result hang must time out");
        assert!(
            format!("{result:#}").contains("timed out waiting for external server result"),
            "unexpected error: {result:#}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        server.abort();
    }

    #[tokio::test]
    async fn cancel_signal_exits_and_closes_websocket() {
        use tokio_tungstenite::tungstenite::Message;

        let (listener, endpoint) = bind_mock_server().await;
        let (received_tx, received_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept client");
            let mut ws = tokio_tungstenite::accept_async(stream)
                .await
                .expect("ws handshake");
            let _ = ws.next().await;
            let _ = received_tx.send(());
            loop {
                match ws.next().await {
                    Some(Ok(Message::Close(_))) | None => break true,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break false,
                }
            }
        });
        let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
        let client = tokio::spawn(async move {
            let long = TransferTimeouts {
                connect: std::time::Duration::from_secs(2),
                send: std::time::Duration::from_secs(2),
                result: std::time::Duration::from_secs(2),
            };
            send_and_receive_with(&endpoint, 16_000, &[0; 8], 8, long, cancel_rx).await
        });
        received_rx.await.expect("server saw audio frame");
        cancel_tx.send(true).expect("send cancel");
        let result = tokio::time::timeout(std::time::Duration::from_secs(1), client)
            .await
            .expect("client exits on cancel")
            .expect("client task joins")
            .expect_err("cancel must return error");
        assert!(
            result.to_string().contains(EXTERNAL_CANCELLED_MESSAGE),
            "unexpected error: {result:#}"
        );
        let closed = tokio::time::timeout(std::time::Duration::from_secs(1), server)
            .await
            .expect("server sees close")
            .expect("server task joins");
        assert!(closed, "client must close the WebSocket before exiting");
    }
}

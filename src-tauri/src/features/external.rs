#![cfg(not(any(target_os = "android", target_os = "ios")))]
//! 外部语音服务：拉起用户本机的 `sherpa-onnx-offline-websocket-server` 进程，
//! 经本机回环 `ws` 转写（GPU 加速走这里）。
//!
//! 具体业务功能，故放在 `features`；只能依赖 `cores`（配置、受管子进程）。
//! 进程句柄由 `cores::supervised_child` 单槽位托管，停止服务与退出进程两路都会查杀。
//! 与服务端约定的线协议见官方离线 websocket 文档（首帧 8 字节头 + 后续音频帧）：
//! 前 4 字节小端为采样率，后 4 字节小端为音频总字节数，之后为 `f32` 小端采样；
//! 服务端回一个文本帧（空结果回单个空格），客户端以 `"Done"` 结束本连接。

use anyhow::Context;
use futures_util::{SinkExt, StreamExt};

/// 外部服务就绪轮询间隔毫秒
const HEALTH_POLL_MS: u64 = 200;
/// 外部服务启动超时秒：大模型冷加载兜底，超时查杀并报错
const STARTUP_TIMEOUT_SECS: u64 = 300;
/// 外部服务 WebSocket 建连超时秒：握手挂起时按阶段超时，不拖住整次转写
const CONNECT_TIMEOUT_SECS: u64 = 5;
/// 外部服务 WebSocket 单帧发送超时秒
const SEND_TIMEOUT_SECS: u64 = 30;
/// 外部服务 WebSocket 等待结果帧超时秒：覆盖推理等待，避免连接挂死占住忙位
const RESULT_TIMEOUT_SECS: u64 = 300;
/// 取消 / 失败时关闭 WebSocket 的等待上限毫秒
const CLOSE_TIMEOUT_MS: u64 = 500;
/// 外部转写取消 / 超时收尾时等待网络任务退出的上限毫秒
pub const TASK_EXIT_TIMEOUT_MS: u64 = 2000;
/// 外部网络阶段错误消息：取消与超时统一口径，便于日志与测试识别
const EXTERNAL_CANCELLED_MESSAGE: &str = "external transcription cancelled";
/// 服务日志文件名：落应用数据目录，避免在进程工作目录写 `./log.txt`
pub const SERVER_LOG_FILE_NAME: &str = "external-server.log";
/// 单个 `ws` 音频帧上限字节：超长音频分片发送，服务端按首帧声明的总字节数拼包
const WS_CHUNK_BYTES: usize = 32 * 1024;
/// `FunASR Nano` 采样参数：与内嵌识别器配置（`asr::build_recognizer_config`）同值，
///
/// 两边走同一组超参，内外模式输出口径一致
const FUNASR_MAX_NEW_TOKENS: u32 = 512;
/// `FunASR Nano` 采样温度：与内嵌配置同值
const FUNASR_TEMPERATURE: &str = "1e-06";
/// `FunASR Nano` 采样 `top-p`：与内嵌配置同值
const FUNASR_TOP_P: &str = "0.8";
/// `FunASR Nano` 随机种子：与内嵌配置同值
const FUNASR_SEED: u32 = 42;
/// `Qwen3-ASR` 生成长度：短音频不及时吐 EOS 会拖出上千 token
/// （1.7B 在 4070 上约 7 秒），256 覆盖约 30 秒中文语音（远超语音指令与测试录制
/// 的典型长度），把最坏情况收敛到约 2 秒；超长音频会被截断（已知取舍）。
/// 服务端默认 128 更激进，内嵌与外部保持一致。
const QWEN3_MAX_NEW_TOKENS: u32 = 256;
/// `Qwen3-ASR` 总长度上限：与内嵌配置同值（服务端默认 512 不够用）
const QWEN3_MAX_TOTAL_LEN: u32 = 8192;
/// `Qwen3-ASR` 采样温度：显式传入，免受服务端默认值漂移影响
const QWEN3_TEMPERATURE: &str = "1e-06";
/// `Qwen3-ASR` 采样 `top-p`：显式传入，免受服务端默认值漂移影响
const QWEN3_TOP_P: &str = "0.8";
/// `Qwen3-ASR` 随机种子：显式传入，免受服务端默认值漂移影响
const QWEN3_SEED: u32 = 42;

/// 外部解码结果：文本 + 音频时长 + 推理耗时；调用方（`asr`）再套后处理链
pub struct ExternalDecode {
    /// 识别文本（句末空格已清，空音频为空串，不算失败）
    pub text: String,
    /// 音频时长秒（展示用）
    pub audio_sec: f64,
    /// 推理耗时毫秒（含本机回环往返）
    pub infer_ms: u32,
}

/// 解析生效线程数：配置 `0` 表示自动（跟随内部模式的核数减一），其余原样生效
pub fn resolve_threads(configured: u32) -> i32 {
    if configured == 0 {
        return crate::features::asr::num_cpus();
    }
    i32::try_from(configured).unwrap_or(1)
}

/// 组装服务端启动参数：文件路径全部派生自模型目录，不手写绝对路径；
///
/// `--model-type` 故意不传：三族都不在服务端的可选值里，传未知值反而导致模型加载两次。
/// 语言映射复用内嵌识别器的同一口径（`sense-voice` 用 `zh`/`yue`，`FunASR` 用中文提示词）。
/// `Qwen3-ASR` 的语言只能按内嵌 `stream` 设置，服务端无对应启动参数，走服务端默认。
pub fn build_server_args(
    spec: &'static crate::features::models::ModelSpec,
    dir: &std::path::Path,
    language: crate::cores::config::AsrLanguage,
    threads: i32,
    provider: crate::cores::config::ServiceProvider,
    port: u16,
    log_file: &std::path::Path,
) -> Vec<String> {
    use crate::features::models::ModelCategory;

    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let mut args = vec![
        format!("--port={port}"),
        format!("--num-work-threads={threads}"),
        format!("--provider={}", provider.as_str()),
        "--decoding-method=greedy_search".to_owned(),
        format!("--log-file={}", log_file.to_string_lossy()),
    ];
    match spec.category {
        ModelCategory::FunasrNano => {
            push_funasr_args(&mut args, spec, &file, language);
        }
        ModelCategory::Qwen3Asr => {
            push_qwen3_args(&mut args, &file);
        }
        ModelCategory::SenseVoice => {
            push_sense_voice_args(&mut args, spec, &file, language);
        }
    }
    args
}

/// `FunASR Nano` 族参数：编码器适配器 / 嵌入 / 大模型 / 分词器目录 + 与内嵌一致的采样参数
fn push_funasr_args(
    args: &mut Vec<String>,
    spec: &'static crate::features::models::ModelSpec,
    file: &dyn Fn(&str) -> String,
    language: crate::cores::config::AsrLanguage,
) {
    args.push(format!(
        "--funasr-nano-encoder-adaptor={}",
        file(spec.funasr_encoder_adaptor)
    ));
    args.push(format!(
        "--funasr-nano-embedding={}",
        file(spec.funasr_embedding)
    ));
    args.push(format!("--funasr-nano-llm={}", file(spec.funasr_llm)));
    args.push(format!("--funasr-nano-tokenizer={}", file("Qwen3-0.6B")));
    args.push(format!(
        "--funasr-nano-max-new-tokens={FUNASR_MAX_NEW_TOKENS}"
    ));
    args.push(format!("--funasr-nano-temperature={FUNASR_TEMPERATURE}"));
    args.push(format!("--funasr-nano-top-p={FUNASR_TOP_P}"));
    args.push(format!("--funasr-nano-seed={FUNASR_SEED}"));
    args.push("--funasr-nano-itn=true".to_owned());
    if let Some(prompt_language) = crate::features::asr::funasr_nano_language(language) {
        args.push(format!("--funasr-nano-language={prompt_language}"));
    }
}

/// `Qwen3-ASR` 族参数：卷积前端 / 编码器 / 解码器 / 分词器目录 + 放大的生成长度
fn push_qwen3_args(args: &mut Vec<String>, file: &dyn Fn(&str) -> String) {
    args.push(format!(
        "--qwen3-asr-conv-frontend={}",
        file("conv_frontend.onnx")
    ));
    args.push(format!("--qwen3-asr-encoder={}", file("encoder.int8.onnx")));
    args.push(format!("--qwen3-asr-decoder={}", file("decoder.int8.onnx")));
    args.push(format!("--qwen3-asr-tokenizer={}", file("tokenizer")));
    args.push(format!("--qwen3-asr-max-new-tokens={QWEN3_MAX_NEW_TOKENS}"));
    args.push(format!("--qwen3-asr-max-total-len={QWEN3_MAX_TOTAL_LEN}"));
    args.push(format!("--qwen3-asr-temperature={QWEN3_TEMPERATURE}"));
    args.push(format!("--qwen3-asr-top-p={QWEN3_TOP_P}"));
    args.push(format!("--qwen3-asr-seed={QWEN3_SEED}"));
}

/// `SenseVoice` 族参数：模型文件 / tokens / 语言 / 逆文本正则化开关
fn push_sense_voice_args(
    args: &mut Vec<String>,
    spec: &'static crate::features::models::ModelSpec,
    file: &dyn Fn(&str) -> String,
    language: crate::cores::config::AsrLanguage,
) {
    args.push(format!("--sense-voice-model={}", file(spec.model_file)));
    args.push(format!(
        "--sense-voice-language={}",
        crate::features::asr::sense_voice_language(spec, language)
    ));
    args.push(format!("--sense-voice-use-itn={}", spec.use_itn));
    args.push(format!("--tokens={}", file("tokens.txt")));
}

/// 校验服务端程序路径：空串视为未配置，不存在或非文件直接拒绝（`spawn` 的报错更晦涩）
pub fn validate_program(program: &str) -> anyhow::Result<()> {
    if program.trim().is_empty() {
        anyhow::bail!("external server path is not configured");
    }
    if !std::path::Path::new(program).is_file() {
        anyhow::bail!("external server program not found: {program}");
    }
    Ok(())
}

/// 本机模式服务端点 URL：当前只生成本机回环，入口已按 URL 设计，后续可扩展远程服务
pub fn local_endpoint(port: u16) -> String {
    format!("ws://127.0.0.1:{port}")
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

/// 端口预检：已被占用直接拒绝，避免误杀用户手动起的服务；
///
/// 预检与服务端实际绑定之间存在竞态，兜底靠就绪轮询超时（服务端绑不上端口就永远不就绪）
fn ensure_port_free(port: u16) -> anyhow::Result<()> {
    match std::net::TcpListener::bind(("127.0.0.1", port)) {
        Ok(_) => Ok(()),
        Err(_) => anyhow::bail!(
            "port {port} is already in use, pick another one or stop the existing service"
        ),
    }
}

/// 拉起服务端进程并等到就绪：日志落应用数据目录；就绪超时查杀并报错；
///
/// 进程句柄进 `supervised_child` 单槽位托管，停止服务与退出进程两路都会查杀
pub async fn spawn_and_wait_ready(
    program: &str,
    args: &[String],
    port: u16,
    endpoint: &str,
    log_path: &std::path::Path,
) -> anyhow::Result<()> {
    ensure_port_free(port)?;
    let log = std::fs::File::create(log_path).with_context(|| {
        format!(
            "failed to create external server log: {}",
            log_path.display()
        )
    })?;
    let child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().context("failed to dup server log handle")?)
        .stderr(log)
        .spawn()
        .context("failed to launch external server (check program path and execute permission)")?;
    crate::cores::supervised_child::set_child(child);
    if let Err(err) = wait_until_ready(endpoint).await {
        crate::cores::supervised_child::kill_child();
        return Err(err);
    }
    Ok(())
}

/// 就绪轮询：直连 `ws` 握手，通即就绪；每次握手受建连超时约束，总等待受启动 deadline 约束；
/// 超时按启动失败结算（调用方负责查杀）
async fn wait_until_ready(endpoint: &str) -> anyhow::Result<()> {
    wait_until_ready_with(
        endpoint,
        std::time::Duration::from_secs(STARTUP_TIMEOUT_SECS),
        std::time::Duration::from_secs(CONNECT_TIMEOUT_SECS),
        std::time::Duration::from_millis(HEALTH_POLL_MS),
    )
    .await
}

/// 就绪轮询参数化实现：单测注入短超时验证每次握手与总 deadline 均生效
async fn wait_until_ready_with(
    endpoint: &str,
    total_timeout: std::time::Duration,
    connect_timeout: std::time::Duration,
    poll_interval: std::time::Duration,
) -> anyhow::Result<()> {
    let deadline = std::time::Instant::now()
        .checked_add(total_timeout)
        .unwrap_or_else(std::time::Instant::now);
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            anyhow::bail!(
                "external server did not become ready within {}s ({endpoint})",
                total_timeout.as_secs()
            );
        }
        let attempt_timeout = connect_timeout.min(remaining);
        if let Ok(Ok((mut ws, _))) =
            tokio::time::timeout(attempt_timeout, tokio_tungstenite::connect_async(endpoint)).await
        {
            let _ = tokio::time::timeout(
                std::time::Duration::from_millis(CLOSE_TIMEOUT_MS),
                ws.close(None),
            )
            .await;
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            anyhow::bail!(
                "external server did not become ready within {}s ({endpoint})",
                total_timeout.as_secs()
            );
        }
        tokio::time::sleep(poll_interval.min(remaining)).await;
    }
}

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
    use crate::features::models::ModelCategory;

    /// 取清单里现成的规格，避免手造 `'static` 引用
    fn spec_of(id: &str) -> &'static crate::features::models::ModelSpec {
        crate::features::models::find_spec(id).expect("registry spec exists")
    }

    #[test]
    fn threads_zero_follows_cpu_count() {
        assert!(resolve_threads(0) > 0);
        assert_eq!(resolve_threads(4), 4);
    }

    #[test]
    fn funasr_args_cover_model_files() {
        let dir = std::path::Path::new("/models/funasr");
        let args = build_server_args(
            spec_of("funasr-nano-int8"),
            dir,
            crate::cores::config::AsrLanguage::Chinese,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        assert!(has("--port=6006"));
        assert!(has("--num-work-threads=3"));
        assert!(has("--provider=cpu"));
        assert!(has("--decoding-method=greedy_search"));
        assert!(has("--log-file=/logs/server.log"));
        assert!(has(
            "--funasr-nano-encoder-adaptor=/models/funasr/encoder_adaptor.int8.onnx"
        ));
        assert!(has(
            "--funasr-nano-embedding=/models/funasr/embedding.int8.onnx"
        ));
        assert!(has("--funasr-nano-llm=/models/funasr/llm.int8.onnx"));
        assert!(has("--funasr-nano-tokenizer=/models/funasr/Qwen3-0.6B"));
        assert!(has("--funasr-nano-language=中文"));
        assert!(!args.iter().any(|arg| arg.starts_with("--model-type")));
    }

    #[test]
    fn funasr_auto_language_omits_prompt_flag() {
        let args = build_server_args(
            spec_of("funasr-nano-int8"),
            std::path::Path::new("/models/funasr"),
            crate::cores::config::AsrLanguage::Auto,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        assert!(
            !args
                .iter()
                .any(|arg| arg.starts_with("--funasr-nano-language"))
        );
    }

    #[test]
    fn qwen3_args_bound_generation_length() {
        let args = build_server_args(
            spec_of("qwen3-1.7b-int8"),
            std::path::Path::new("/models/qwen3"),
            crate::cores::config::AsrLanguage::Chinese,
            2,
            crate::cores::config::ServiceProvider::Cuda,
            7006,
            std::path::Path::new("/logs/server.log"),
        );
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        assert!(has("--provider=cuda"));
        assert!(has("--qwen3-asr-encoder=/models/qwen3/encoder.int8.onnx"));
        assert!(has("--qwen3-asr-decoder=/models/qwen3/decoder.int8.onnx"));
        assert!(has(
            "--qwen3-asr-conv-frontend=/models/qwen3/conv_frontend.onnx"
        ));
        assert!(has("--qwen3-asr-tokenizer=/models/qwen3/tokenizer"));
        assert!(has("--qwen3-asr-max-new-tokens=256"));
        assert!(has("--qwen3-asr-max-total-len=8192"));
    }

    #[test]
    fn sense_voice_args_follow_spec_and_language() {
        let cantonese = build_server_args(
            spec_of("sense-voice-yue-int8"),
            std::path::Path::new("/models/sense"),
            crate::cores::config::AsrLanguage::Chinese,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        let has = |flag: &str| cantonese.iter().any(|arg| arg == flag);
        assert!(has("--sense-voice-model=/models/sense/model.int8.onnx"));
        assert!(has("--sense-voice-language=yue"));
        assert!(has("--tokens=/models/sense/tokens.txt"));

        let auto = build_server_args(
            spec_of("sense-voice-int8"),
            std::path::Path::new("/models/sense"),
            crate::cores::config::AsrLanguage::Auto,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        assert!(auto.iter().any(|arg| arg == "--sense-voice-language=auto"));
        assert!(auto.iter().any(|arg| arg == "--sense-voice-use-itn=true"));
    }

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

    #[test]
    fn program_validation_rejects_blank_and_missing() {
        assert!(validate_program("").is_err());
        assert!(validate_program("   ").is_err());
        assert!(validate_program("/definitely/not/a/server/binary").is_err());
    }

    #[test]
    fn occupied_port_fails_precheck() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("ephemeral port binds");
        let port = listener.local_addr().expect("listener has addr").port();
        assert!(ensure_port_free(port).is_err());
    }

    #[test]
    fn category_coverage_is_total() {
        // 新增模型族必须同步补参数映射，缺 arm 直接编译失败
        for category in [
            ModelCategory::FunasrNano,
            ModelCategory::Qwen3Asr,
            ModelCategory::SenseVoice,
        ] {
            let id = match category {
                ModelCategory::FunasrNano => "funasr-nano-int8",
                ModelCategory::Qwen3Asr => "qwen3-1.7b-int8",
                ModelCategory::SenseVoice => "sense-voice-int8",
            };
            let args = build_server_args(
                spec_of(id),
                std::path::Path::new("/models/x"),
                crate::cores::config::AsrLanguage::Chinese,
                1,
                crate::cores::config::ServiceProvider::Coreml,
                6006,
                std::path::Path::new("/logs/server.log"),
            );
            assert!(args.iter().any(|arg| arg == "--provider=coreml"));
        }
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
    async fn ready_handshake_hang_respects_total_deadline() {
        let (_listener, endpoint) = bind_mock_server().await;
        let started = std::time::Instant::now();
        let result = wait_until_ready_with(
            &endpoint,
            std::time::Duration::from_millis(180),
            std::time::Duration::from_millis(40),
            std::time::Duration::from_millis(20),
        )
        .await
        .expect_err("handshake hang must not become ready");
        assert!(
            result.to_string().contains("did not become ready"),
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

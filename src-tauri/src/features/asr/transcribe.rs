//! 音频文件转写：路径守卫、排队、内外模式解码与后处理。

use crate::cores::config::{NumberConversion, load_strip_trailing_punct};
use crate::features::indicator::IndicatorRecognitionKind;
use crate::features::lexicon::TextSegment;

use super::recognizer::transcribe_blocking;
use super::state::{
    DecodeSlot, QUEUE_WAIT_SECS, TRANSCRIBE_CANCEL_POLL_MS, TRANSCRIBE_CANCELLED_MESSAGE,
    TRANSCRIBE_TIMEOUT_SECS, busy_or_stopped_error, clear_busy, put_back_recognizer,
    take_decode_slot, take_transcribe_cancel, transcribe_queue_lock,
};
use super::types::TranscribeResult;

/// 去掉 Windows 规范化路径的 `\\?\` 前缀（含 `\\?\UNC\` 网络路径）；无前缀原样返回。
/// `within_dir_windows` 与非 Windows 的 `is_within_dir` 共用。纯函数，可单测。
pub fn strip_verbatim_prefix_str(text: &str) -> String {
    text.strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| text.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| text.to_owned())
}

/// Windows 归属判定：统一分隔符、去 `\\?\` 前缀后忽略大小写比较，
/// 保证 `C:\AppData` 不匹配 `C:\AppDataEvil\a.wav`。
/// 用字符串比较而非 `Component`，Linux 单测也能覆盖 Windows 分支。纯函数，可单测。
#[cfg_attr(not(windows), allow(dead_code))]
pub fn within_dir_windows(file: &std::path::Path, root: &std::path::Path) -> bool {
    fn normalize(text: &str) -> String {
        let unified = text.replace('/', "\\");
        let stripped = strip_verbatim_prefix_str(&unified);
        stripped.trim_end_matches('\\').to_lowercase()
    }
    let file = normalize(&file.to_string_lossy());
    let root = normalize(&root.to_string_lossy());
    if root.is_empty() {
        return false;
    }
    file == root || file.starts_with(&format!("{root}\\"))
}

/// 路径归属判定：两侧须已规范化；Windows 去前缀并忽略大小写，
/// 其他平台直接按组件比较。纯函数，可单测。
pub fn is_within_dir(file: &std::path::Path, root: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        within_dir_windows(file, root)
    }
    #[cfg(not(windows))]
    {
        let file = std::path::PathBuf::from(strip_verbatim_prefix_str(&file.to_string_lossy()));
        let root = std::path::PathBuf::from(strip_verbatim_prefix_str(&root.to_string_lossy()));
        file.starts_with(root)
    }
}

/// 转写音频文件（词库后处理版）：服务必须运行中；路径收敛到应用数据目录内，目录外拒绝；
///
/// 识别器取出独占使用后归还；归还时服务已被停止则直接释放。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn transcribe_file(
    app: &tauri::AppHandle,
    path: &str,
) -> anyhow::Result<TranscribeResult> {
    transcribe_file_inner(app, path, true, IndicatorRecognitionKind::Text).await
}

/// 转写音频文件（原始文本版，供指令触发匹配用）：除跳过词库后处理外与常规转写一致
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn transcribe_file_raw(
    app: &tauri::AppHandle,
    path: &str,
) -> anyhow::Result<TranscribeResult> {
    transcribe_file_inner(app, path, false, IndicatorRecognitionKind::Directive).await
}

/// 转写音频文件：服务必须运行中；路径收敛到应用数据目录内，目录外拒绝；
///
/// 识别器取出独占使用后归还；归还时服务已被停止则直接释放。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn transcribe_file_inner(
    app: &tauri::AppHandle,
    path: &str,
    post_process: bool,
    recognition_kind: IndicatorRecognitionKind,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;
    use tauri::Manager;

    let root = app
        .path()
        .app_data_dir()
        .context("failed to resolve app data dir")?;
    let canonical = std::path::Path::new(path)
        .canonicalize()
        .context("audio file not found")?;
    // 两侧都规范化后再比较：Windows 的 `canonicalize` 给文件加 `\\?\` 前缀，
    // 根目录不规范化会误判为目录外（录制后立刻转写也被拒绝即此因）
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.clone());
    if !is_within_dir(&canonical, &canonical_root) {
        log::warn!(
            "reject transcribe outside app data: file={} root={}",
            canonical.display(),
            canonical_root.display()
        );
        anyhow::bail!("audio file is outside app data dir");
    }
    // 路径校验先行：目录外请求不占排队位；排队超限按实际状态报忙/未运行
    let _queue_guard = tokio::time::timeout(
        std::time::Duration::from_secs(QUEUE_WAIT_SECS),
        transcribe_queue_lock().lock(),
    )
    .await
    .map_err(|_| busy_or_stopped_error())?;
    // 识别指示：取得排队锁后进入识别态，guard 在所有退出路径（含错误/取消/超时）恢复空闲
    let _recognizing = crate::features::indicator::begin_recognizing(recognition_kind);
    match take_decode_slot()? {
        DecodeSlot::Internal {
            generation,
            recognizer,
            stream_language,
        } => {
            transcribe_internal(
                app,
                canonical,
                generation,
                recognizer,
                stream_language,
                post_process,
            )
            .await
        }
        DecodeSlot::External {
            generation,
            endpoint,
        } => transcribe_external(app, &canonical, generation, endpoint, post_process).await,
    }
}

/// 内部模式转写：识别器取出独占使用后按代归还；取消/超时分离等待其结束再归还
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn transcribe_internal(
    app: &tauri::AppHandle,
    canonical: std::path::PathBuf,
    generation: u64,
    recognizer: sherpa_onnx::OfflineRecognizer,
    stream_language: Option<&'static str>,
    post_process: bool,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;

    // 进入解码等待即清掉陈旧取消（停服务残留的置位不应误杀下一次转写）
    take_transcribe_cancel();
    // 取消感知的等待：onnx 解码不可中断，取消/超时均分离等待其结束再按代归还，
    // 调用方提前结算（取消 200ms 内响应，超时按常量），回收前的新转写报“忙”
    let deadline = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(TRANSCRIBE_TIMEOUT_SECS))
        .unwrap_or_else(std::time::Instant::now);
    let mut task = tokio::task::spawn_blocking(move || {
        let outcome = transcribe_blocking(&recognizer, &canonical, stream_language);
        (recognizer, outcome)
    });
    let task_outcome = loop {
        tokio::select! {
            join = &mut task => {
                break join.context("transcribe task failed")?;
            }
            () = tokio::time::sleep(std::time::Duration::from_millis(TRANSCRIBE_CANCEL_POLL_MS)) => {
                if take_transcribe_cancel() {
                    tokio::spawn(async move {
                        match task.await {
                            Ok((recognizer, _)) => put_back_recognizer(generation, recognizer),
                            Err(_) => clear_busy(generation),
                        }
                    });
                    return Err(anyhow::anyhow!(TRANSCRIBE_CANCELLED_MESSAGE));
                }
                if std::time::Instant::now() >= deadline {
                    tokio::spawn(async move {
                        match task.await {
                            Ok((recognizer, _)) => put_back_recognizer(generation, recognizer),
                            Err(_) => clear_busy(generation),
                        }
                    });
                    return Err(busy_or_stopped_error()).context(format!(
                        "transcription timed out after {TRANSCRIBE_TIMEOUT_SECS}s"
                    ));
                }
            }
        }
    };
    let (recognizer, outcome) = task_outcome;
    // 归还识别器：按代归还，期间被停止或换新则直接释放旧句柄，不覆盖新状态
    put_back_recognizer(generation, recognizer);
    if !post_process {
        return outcome;
    }
    outcome.map(|result| post_process_result(app, result))
}

/// 外部模式转写：经 WebSocket 端点取文本，再套同一后处理链；
///
/// 取消/超时口径与内部模式一致（取消 200ms 内响应、超时按常量），忙位按代清理；
/// 与内部 ONNX 的分离等待不同，外部网络任务可通知取消：置位信号后等待其关闭连接退出，
/// 退出超时直接 abort，避免任务与 `busy` 长期残留。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn transcribe_external(
    app: &tauri::AppHandle,
    path: &std::path::Path,
    generation: u64,
    endpoint: String,
    post_process: bool,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;

    // 进入解码等待即清掉陈旧取消（停服务残留的置位不应误杀下一次转写）
    take_transcribe_cancel();
    let owned = path.to_owned();
    let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
    let mut task = tokio::spawn(async move {
        crate::features::external::decode_file_cancellable(&endpoint, &owned, cancel_rx).await
    });
    let deadline = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(TRANSCRIBE_TIMEOUT_SECS))
        .unwrap_or_else(std::time::Instant::now);
    let outcome = loop {
        tokio::select! {
            join = &mut task => break join,
            () = tokio::time::sleep(std::time::Duration::from_millis(TRANSCRIBE_CANCEL_POLL_MS)) => {
                if take_transcribe_cancel() {
                    cancel_external_task(&cancel_tx, &mut task, generation).await;
                    return Err(anyhow::anyhow!(TRANSCRIBE_CANCELLED_MESSAGE));
                }
                if std::time::Instant::now() >= deadline {
                    cancel_external_task(&cancel_tx, &mut task, generation).await;
                    return Err(busy_or_stopped_error()).context(format!(
                        "transcription timed out after {TRANSCRIBE_TIMEOUT_SECS}s"
                    ));
                }
            }
        }
    };
    // 占位释放：按代清忙（成功与失败路径都释放）；期间被停止则槽已空，清忙为无操作
    clear_busy(generation);
    let decoded = outcome.context("transcribe task failed")??;
    let result = TranscribeResult {
        text: decoded.text,
        audio_sec: decoded.audio_sec,
        infer_ms: decoded.infer_ms,
        segments: Vec::new(),
    };
    if !post_process {
        return Ok(result);
    }
    Ok(post_process_result(app, result))
}

/// 取消 / 超时外部网络任务：置位取消信号 → 限时等待其关闭连接退出 → 超时 abort → 清忙位
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn cancel_external_task(
    cancel_tx: &tokio::sync::watch::Sender<bool>,
    task: &mut tokio::task::JoinHandle<anyhow::Result<crate::features::external::ExternalDecode>>,
    generation: u64,
) {
    let _ = cancel_tx.send(true);
    let exit_timeout =
        std::time::Duration::from_millis(crate::features::external::TASK_EXIT_TIMEOUT_MS);
    if tokio::time::timeout(exit_timeout, &mut *task)
        .await
        .is_err()
    {
        task.abort();
        let _ = task.await;
    }
    clear_busy(generation);
}

/// 后处理纯编排：先剥原始句末标点，再词库替换，最后数字转换；片段随替换链路自然对齐
pub fn post_process_text(
    raw: &str,
    strip_set: &str,
    number_mode: NumberConversion,
    apply_lexicon: impl FnOnce(&str) -> (String, Vec<TextSegment>),
) -> (String, Vec<TextSegment>) {
    let stripped = crate::features::output::strip_trailing_punct(raw, strip_set);
    let (text, segments) = apply_lexicon(stripped);
    // 数字转换只作用于词库未改动的区间：词库 `Replacement` 区已定稿，跳过以免两层痕迹叠加
    crate::features::number_conversion::apply_number_detailed(&text, segments, number_mode)
}

/// 句末剥离 → 词库后处理 → 数字转换：与投递文本同口径，记录、回显、投递三处一致；内外模式共用
pub fn post_process_result(
    app: &tauri::AppHandle,
    mut result: TranscribeResult,
) -> TranscribeResult {
    let strip_set = crate::cores::config::load_strip_trailing_punct(app);
    let number_mode = crate::cores::config::load_number_conversion(app);
    let (text, segments) = post_process_text(&result.text, &strip_set, number_mode, |stripped| {
        crate::features::lexicon::apply_lexicon_detailed(app, stripped)
    });
    result.text = text;
    result.segments = segments;
    result
}

/// 转写音频文件；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn transcribe_file(
    _app: &tauri::AppHandle,
    _path: &str,
) -> anyhow::Result<TranscribeResult> {
    Err(anyhow::anyhow!("transcription is not supported on mobile"))
}

/// 转写音频文件（原始文本版）；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn transcribe_file_raw(
    _app: &tauri::AppHandle,
    _path: &str,
) -> anyhow::Result<TranscribeResult> {
    Err(anyhow::anyhow!("transcription is not supported on mobile"))
}

//! 模型下载、续传、进度事件与取消清理。

use anyhow::Context;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::archive::extract_package;
use super::fs::{free_bytes, is_custom_dir, models_root};
use super::registry::{
    DownloadPhase, MODEL_DOWNLOAD_PROGRESS_EVENT, ModelSpec, ModelStatus, find_spec,
};
use super::verify::verify_model;

/// 下载进度事件载荷：`id` 区分并发模型（当前一次只跑一个，并发直接拒绝）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DownloadProgress {
    /// 模型 id
    pub id: String,
    /// 当前阶段
    pub phase: DownloadPhase,
    /// 累计字节数（下载阶段）或已解压条目数（解压阶段）
    pub downloaded: u64,
    /// 总字节数（下载阶段，服务端未提供时为 `None`）；解压阶段恒为 `None`
    pub total: Option<u64>,
    /// 当前处理文件名（仅解压阶段）
    pub current: Option<String>,
}

/// 下载进度发射节流：与更新器同口径（200ms 一次或 ≥1% 进展），避免高频刷屏
pub(super) struct ProgressThrottle {
    last_emit: Option<std::time::Instant>,
    last_percent: u64,
}

impl ProgressThrottle {
    pub(super) const fn new() -> Self {
        Self {
            last_emit: None,
            last_percent: 0,
        }
    }

    /// 是否发射本次进度：首次必放行；之后需满 200ms 或前进 ≥1%
    pub(super) fn allow(&mut self, downloaded: u64, total: Option<u64>) -> bool {
        const WINDOW_MS: u128 = 200;
        let due = self
            .last_emit
            .is_none_or(|at| at.elapsed().as_millis() >= WINDOW_MS);
        let advanced = total
            .filter(|total| *total > 0)
            .is_some_and(|total| downloaded.saturating_mul(100) / total > self.last_percent);
        if !due && !advanced {
            return false;
        }
        self.last_emit = Some(std::time::Instant::now());
        if let Some(total) = total.filter(|total| *total > 0) {
            self.last_percent = downloaded.saturating_mul(100) / total;
        }
        true
    }
}

/// 进行中的下载任务：取消走 `AbortHandle`，命令层只做薄封装
pub(super) type DownloadMap = HashMap<&'static str, tokio::task::AbortHandle>;

/// 下载任务表：进程内串行化“同模型重复下载”，与 `config` 的写锁同理收敛到一处
pub(super) fn downloads_lock() -> &'static Mutex<DownloadMap> {
    static LOCK: OnceLock<Mutex<DownloadMap>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 取任务表；锁毒化时记日志后继续（读多写少，半写风险低）
pub(super) fn lock_downloads() -> std::sync::MutexGuard<'static, DownloadMap> {
    downloads_lock().lock().unwrap_or_else(|poison| {
        log::error!("model download map lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 发射下载进度事件；失败只记日志（前端靠命令结算刷新兜底）
pub(super) fn emit_progress(app: &tauri::AppHandle, payload: DownloadProgress) {
    use tauri::Emitter;

    if let Err(err) = app.emit(MODEL_DOWNLOAD_PROGRESS_EVENT, payload) {
        log::debug!("failed to emit model download progress: {err:#}");
    }
}

/// 下载并解压模型：后台长任务，调用方切页不影响；完成靠命令结算通知
/// （仅桌面端，移动端直接报错；同模型并发下载直接拒绝）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn download_model(app: &tauri::AppHandle, id: &str) -> anyhow::Result<()> {
    let spec = find_spec(id).context("unknown model id")?;
    if is_custom_dir(app, spec) {
        anyhow::bail!("custom model dir is set, clear it before downloading");
    }
    if spec.manual {
        anyhow::bail!(
            "manual model has no download link, place files into the model dir and verify"
        );
    }
    let app_owned = app.clone();
    let rx = {
        let mut running = lock_downloads();
        if running.contains_key(spec.id) {
            anyhow::bail!("model is already downloading");
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = tokio::spawn(async move {
            let result = download_with_retry(&app_owned, spec).await;
            lock_downloads().remove(spec.id);
            crate::features::tray::invalidate_models();
            crate::cores::tray::refresh_menu(&app_owned);
            let _ = tx.send(result);
        });
        running.insert(spec.id, handle.abort_handle());
        rx
    };
    rx.await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("model download cancelled")))
}

/// 下载并解压模型；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn download_model(_app: &tauri::AppHandle, _id: &str) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("model download is not supported on mobile"))
}

/// 取消下载：存在任务则中断并清理 `.part` 包与解压暂存目录；无任务返回错误
pub fn cancel_download(app: &tauri::AppHandle, id: &str) -> anyhow::Result<()> {
    let spec = find_spec(id).context("unknown model id")?;
    let handle = lock_downloads()
        .remove(spec.id)
        .context("model is not downloading")?;
    handle.abort();
    let part = part_path(app, spec)?;
    if part.is_file() {
        std::fs::remove_file(&part).context("failed to remove partial package")?;
    }
    // 解压中取消同样清暂存目录，下次下载从干净状态开始
    let staging = staging_dir(&models_root(app)?, spec.id);
    if staging.is_dir() {
        std::fs::remove_dir_all(&staging).context("failed to remove staging dir")?;
    }
    Ok(())
}

/// 下载包暂存路径：`<app_data>/models/<tarball>.part`，与最终目录分离，
/// 未完成前不污染状态判定（`list_models` 只看模型目录）
pub(super) fn part_path(
    app: &tauri::AppHandle,
    spec: &ModelSpec,
) -> anyhow::Result<std::path::PathBuf> {
    Ok(models_root(app)?.join(format!("{}.part", spec.tarball)))
}

/// 解压暂存目录：形如 `<models_root>/.demo.extracting`；取消与重试清理走同一路径
pub(super) fn staging_dir(models_root: &std::path::Path, id: &str) -> std::path::PathBuf {
    models_root.join(format!(".{id}.extracting"))
}

/// 下载重试：断网/抖动常见，大包从头重下；每次尝试前清残留 `.part`，最终失败清暂存目录
pub(super) const MAX_DOWNLOAD_ATTEMPTS: u32 = 3;

/// 不可重试的失败口径：空间不足与包校验失败重来也没用，直接交命令层报错；
/// 其余（断网/停滞/服务端错误）退避重试。按错误链全文匹配，各口径文案由单测锁定
pub(super) fn is_retryable_error(err: &anyhow::Error) -> bool {
    const FATAL_MARKERS: &[&str] = &[
        "not enough disk space",
        "failed verification",
        "size mismatch",
    ];
    let report = format!("{err:#}");
    !FATAL_MARKERS.iter().any(|marker| report.contains(marker))
}

/// 带重试的下载：单次失败（停滞/断流/校验不过）退避后重来，3 次仍失败才交命令层报错
///
/// 续传语义：可重试失败保留 `.part` 残留，下次尝试从断点续下；
/// 不可重试失败（空间不足/校验失败）删残留与暂存目录，避免脏包误导后人。
async fn download_with_retry(
    app: &tauri::AppHandle,
    spec: &'static ModelSpec,
) -> anyhow::Result<()> {
    let mut attempt = 0_u32;
    loop {
        attempt += 1;
        match download_inner(app, spec).await {
            Ok(()) => return Ok(()),
            Err(err) => {
                if !is_retryable_error(&err) {
                    if let Ok(part) = part_path(app, spec) {
                        std::fs::remove_file(&part).ok();
                    }
                    if let Ok(root) = models_root(app) {
                        std::fs::remove_dir_all(staging_dir(&root, spec.id)).ok();
                    }
                    return Err(err).context("model download failed (not retryable)");
                }
                if attempt >= MAX_DOWNLOAD_ATTEMPTS {
                    if let Ok(root) = models_root(app) {
                        std::fs::remove_dir_all(staging_dir(&root, spec.id)).ok();
                    }
                    return Err(err)
                        .context(format!("model download failed after {attempt} attempts"));
                }
                log::warn!("model download attempt {attempt} failed, retrying: {err:#}");
                tokio::time::sleep(std::time::Duration::from_secs(u64::from(attempt))).await;
            }
        }
    }
}

/// 解析 `Content-Range: bytes from-to/total` 的全量字节数；格式不对返回 `None`
pub(super) fn parse_content_range_total(header: &str) -> Option<u64> {
    header.rsplit('/').next()?.trim().parse().ok()
}

/// 下载前空间预检：压缩包 + 解压后文件总和 + 余量；空间不足直接拒绝，不浪费下载时间
pub(super) fn ensure_free_space(
    app: &tauri::AppHandle,
    spec: &ModelSpec,
    total: Option<u64>,
) -> anyhow::Result<()> {
    /// 解压与落盘余量：文件系统块对齐与日志开销
    const MARGIN_BYTES: u64 = 64 * 1024 * 1024;

    let package = total
        .filter(|total| *total > 0)
        .unwrap_or(spec.tarball_bytes);
    let extracted: u64 = spec.files.iter().map(|file| file.size).sum();
    let required = package
        .saturating_add(extracted)
        .saturating_add(MARGIN_BYTES);
    match free_bytes(&models_root(app)?) {
        Some(free) if free < required => {
            anyhow::bail!("not enough disk space: need {required} bytes, only {free} available")
        }
        // 取不到剩余空间则放行，靠写入失败兜底（见 `download_with_retry` 清理）
        Some(_) | None => Ok(()),
    }
}

/// 下载前检查：上游包体积变化告警 + 磁盘空间预检；失败直接拒绝，不浪费下载时间
pub(super) fn preflight_download(
    app: &tauri::AppHandle,
    spec: &ModelSpec,
    total: Option<u64>,
) -> anyhow::Result<()> {
    // 上游重发同名包时字节数会变：只告警不断言，最终以解压后 `verify_model` 为准
    if let Some(total) = total.filter(|total| *total > 0)
        && spec.tarball_bytes > 0
        && total != spec.tarball_bytes
    {
        log::warn!(
            "model package size changed upstream for {}: expected {} bytes, got {total}",
            spec.id,
            spec.tarball_bytes
        );
    }
    // 大包（0.8～2.4GB）下载前先看空间，不够直接拒绝
    ensure_free_space(app, spec, total)
}

/// 拉包建连（含断点续传协商）：`.part` 残留即带 `Range` 请求；
/// 服务端不支持续传（200）或区间失效时丢弃残留全量重下；
/// 返回（响应，是否续传，续传起点）。
async fn fetch_package_response(
    client: &reqwest::Client,
    spec: &'static ModelSpec,
    part: &std::path::Path,
    resume_from: u64,
) -> anyhow::Result<(reqwest::Response, bool, u64)> {
    let mut request = client.get(spec.download_url());
    if resume_from > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={resume_from}-"));
    }
    let response = request
        .send()
        .await
        .context("failed to start model download")?;
    let resumed = response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if resume_from > 0 && !resumed {
        log::info!("server ignored range request, restarting download from scratch");
        std::fs::remove_file(part).ok();
        let response = client
            .get(spec.download_url())
            .send()
            .await
            .context("failed to restart model download")?;
        return Ok((response, false, 0));
    }
    Ok((response, resumed, if resumed { resume_from } else { 0 }))
}

/// 取包全量字节数：206 时 `content_length` 只是剩余量，从 `Content-Range` 取全量
pub(super) fn package_total(
    response: &reqwest::Response,
    resumed: bool,
    resume_from: u64,
) -> Option<u64> {
    if !resumed {
        return response.content_length();
    }
    response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_content_range_total)
        .or_else(|| resume_from.checked_add(response.content_length().unwrap_or(0)))
}

/// 流式落盘：续传追加、全量截断；进度节流推送；结束做全量字节核对
async fn stream_to_part(
    app: &tauri::AppHandle,
    spec: &'static ModelSpec,
    response: reqwest::Response,
    part: &std::path::Path,
    resumed: bool,
    resume_from: u64,
    total: Option<u64>,
) -> anyhow::Result<()> {
    use futures_util::StreamExt as _;
    use std::io::Write as _;

    /// 相邻数据包最大间隔：超时即判停滞，避免弱网下无限挂起
    const IDLE_TIMEOUT_SECS: u64 = 60;

    let response = response
        .error_for_status()
        .context("model download request failed")?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(resumed)
        .write(true)
        .truncate(!resumed)
        .open(part)
        .context("failed to open partial package")?;
    let mut downloaded = resume_from;
    let mut throttle = ProgressThrottle::new();
    emit_progress(
        app,
        DownloadProgress {
            id: spec.id.to_owned(),
            phase: DownloadPhase::Download,
            downloaded,
            total,
            current: None,
        },
    );
    let mut stream = response.bytes_stream();
    loop {
        let next = tokio::time::timeout(
            std::time::Duration::from_secs(IDLE_TIMEOUT_SECS),
            stream.next(),
        )
        .await;
        let chunk = match next {
            Ok(Some(Ok(chunk))) => chunk,
            Ok(Some(Err(err))) => {
                return Err(err).context("failed to read model download stream");
            }
            Ok(None) => break,
            Err(_) => {
                anyhow::bail!("model download stalled: no data for {IDLE_TIMEOUT_SECS}s");
            }
        };
        file.write_all(&chunk)
            .context("failed to write partial package")?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if throttle.allow(downloaded, total) {
            emit_progress(
                app,
                DownloadProgress {
                    id: spec.id.to_owned(),
                    phase: DownloadPhase::Download,
                    downloaded,
                    total,
                    current: None,
                },
            );
        }
    }
    drop(file);
    Ok(())
}

/// 下载主体：拉包（断点续传）→ 改名 → 解压 → 校验；任一步失败直接返回错误
///
/// 续传语义：`.part` 残留即为续传起点（重试/取消后下次接着下）；
/// 服务端不支持 `Range` 时回落全量重下；上游改包导致体积变化时丢弃残留重下。
async fn download_inner(app: &tauri::AppHandle, spec: &'static ModelSpec) -> anyhow::Result<()> {
    let part = part_path(app, spec)?;
    let resume_from = std::fs::metadata(&part).map_or(0, |meta| meta.len());

    let client = reqwest::Client::builder()
        .user_agent("asr-studio-desktop")
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .context("failed to build http client")?;
    let (response, resumed, resume_from) =
        fetch_package_response(&client, spec, &part, resume_from).await?;
    let total = package_total(&response, resumed, resume_from);

    // 残留比全量还大：上游改包，丢弃重下
    if let Some(total) = total.filter(|total| *total > 0)
        && resume_from > total
    {
        log::warn!("stale partial package larger than remote, restarting download");
        std::fs::remove_file(&part).ok();
        return Err(anyhow::anyhow!(
            "remote model package changed, retry download"
        ));
    }

    // 上游重发同名包时字节数会变：只告警不断言，最终以解压后 `verify_model` 为准
    preflight_download(app, spec, total)?;

    stream_to_part(app, spec, response, &part, resumed, resume_from, total).await?;
    let downloaded = std::fs::metadata(&part)
        .context("failed to stat package")?
        .len();
    if let Some(total) = total.filter(|total| *total > 0)
        && downloaded != total
    {
        std::fs::remove_file(&part).ok();
        anyhow::bail!("downloaded package size mismatch: {downloaded} != {total}");
    }
    emit_progress(
        app,
        DownloadProgress {
            id: spec.id.to_owned(),
            phase: DownloadPhase::Download,
            downloaded,
            total,
            current: None,
        },
    );

    extract_package(app, spec, &part).await?;
    std::fs::remove_file(&part).ok();

    let report = verify_model(app, spec.id)?;
    if report.status != ModelStatus::Ready {
        anyhow::bail!("extracted model failed verification: {:?}", report.missing);
    }
    Ok(())
}

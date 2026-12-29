//! 服务启停与快捷键注册对账。

use super::recognizer::{build_recognizer_config, stream_language_for};
use super::state::{
    LOAD_TIMEOUT_SECS, LoadedService, ServiceBackend, clear_placeholder_and_refresh, lock_service,
    next_generation, request_cancel_transcription,
};
use super::types::*;

/// 启动服务：按配置的服务模式分发；内部模式走内嵌识别器，外部模式拉起本机服务进程。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn start(app: &tauri::AppHandle, model_id: &str) -> anyhow::Result<()> {
    if crate::cores::config::load_service_mode(app) == crate::cores::config::ServiceMode::External {
        return start_external(app, model_id).await;
    }
    start_internal(app, model_id).await
}

/// 外部模式启动：校验程序路径与模型就绪，拉起服务进程并等到就绪；
///
/// 占位与代际语义与内部模式一致：并发启动互斥，失败清占位；成功后注册语音快捷键。
/// （仅桌面端）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn start_external(app: &tauri::AppHandle, model_id: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    use tauri::Manager;

    let spec = crate::features::models::find_spec(model_id).context("unknown model id")?;
    let language = crate::cores::config::load_asr_language(app);
    let program = crate::cores::config::load_service_server_path(app);
    crate::features::external::validate_program(&program)?;
    let port = crate::cores::config::load_service_port(app);
    let endpoint = crate::features::external::local_endpoint(port);
    let threads =
        crate::features::external::resolve_threads(crate::cores::config::load_service_threads(app));
    let provider = crate::cores::config::load_service_provider(app);
    let generation = next_generation();
    {
        // 单守卫内检查并占位：两路并发 `start` 不会同时通过检查（TOCTOU 已堵）
        let mut guard = lock_service();
        if guard.is_some() {
            anyhow::bail!("service is already running or starting");
        }
        *guard = Some(LoadedService {
            model_id: spec.id,
            display_name: spec.display_name,
            load_ms: 0,
            backend: ServiceBackend::External {
                endpoint: endpoint.clone(),
                ready: false,
            },
            busy: false,
            generation,
        });
    }
    crate::cores::tray::refresh_menu(app);
    let report = match crate::features::models::verify_model(app, spec.id) {
        Ok(report) => report,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    if report.status != crate::features::models::ModelStatus::Ready {
        clear_placeholder_and_refresh(app, generation);
        anyhow::bail!("model is not ready, download and verify it first");
    }
    let dir = match crate::features::models::resolve_model_dir(app, spec) {
        Ok(dir) => dir,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let log_path = match app
        .path()
        .app_data_dir()
        .context("failed to resolve app data dir")
    {
        Ok(path) => path.join(crate::features::external::SERVER_LOG_FILE_NAME),
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let args = crate::features::external::build_server_args(
        spec, &dir, language, threads, provider, port, &log_path,
    );
    let started = std::time::Instant::now();
    if let Err(err) =
        crate::features::external::spawn_and_wait_ready(&program, &args, port, &endpoint, &log_path)
            .await
    {
        clear_placeholder_and_refresh(app, generation);
        return Err(err);
    }
    let load_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut guard = lock_service();
    // 只认同代占位：期间被停止重起（新代际）则丢弃，不覆盖新服务
    if let Some(service) = guard.as_mut()
        && service.generation == generation
    {
        service.load_ms = load_ms;
        if let ServiceBackend::External { ready, .. } = &mut service.backend {
            *ready = true;
        }
    }
    drop(guard);
    // 启动成功才开始监听语音、快捷词库与指令快捷键：注册存量组合，失败只记日志，
    // 前端在启动结算后经 `is_shortcut_registered` 自行提示换组合
    crate::cores::shortcut::set_voice_active(app, true);
    crate::cores::shortcut::set_quick_lexicon_active(app, true);
    crate::cores::shortcut::set_directive_active(app, true);
    crate::features::indicator::on_service_started(app);
    crate::cores::tray::refresh_menu(app);
    Ok(())
}

/// 内部模式启动：先校验模型就绪（未下载或不完整直接拒绝），再阻塞加载；
///
/// 同一时刻只允许一个服务：运行中或启动中重复调用直接报错，
/// 换模型由调用方先停再启（前端自动串行）。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn start_internal(app: &tauri::AppHandle, model_id: &str) -> anyhow::Result<()> {
    use anyhow::Context;

    let spec = crate::features::models::find_spec(model_id).context("unknown model id")?;
    // 语言在加载时定格：SenseVoice / FunASR Nano 写进识别器配置，Qwen3 存到服务实例；
    // 运行中改配置需重启服务才生效（前端据此走停旧启新）
    let language = crate::cores::config::load_asr_language(app);
    let generation = next_generation();
    {
        // 单守卫内检查并占位：两路并发 `start` 不会同时通过检查（TOCTOU 已堵）
        let mut guard = lock_service();
        if guard.is_some() {
            anyhow::bail!("service is already running or starting");
        }
        *guard = Some(LoadedService {
            model_id: spec.id,
            display_name: spec.display_name,
            load_ms: 0,
            backend: ServiceBackend::Internal {
                recognizer: None,
                stream_language: stream_language_for(spec.category, language),
            },
            busy: false,
            generation,
        });
    }
    crate::cores::tray::refresh_menu(app);
    let report = match crate::features::models::verify_model(app, spec.id) {
        Ok(report) => report,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    if report.status != crate::features::models::ModelStatus::Ready {
        clear_placeholder_and_refresh(app, generation);
        anyhow::bail!("model is not ready, download and verify it first");
    }

    let dir = match crate::features::models::resolve_model_dir(app, spec) {
        Ok(dir) => dir,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let config = build_recognizer_config(spec, &dir, language);
    let started = std::time::Instant::now();
    let mut load_task =
        tokio::task::spawn_blocking(move || sherpa_onnx::OfflineRecognizer::create(&config));
    let load_outcome = if let Ok(join) = tokio::time::timeout(
        std::time::Duration::from_secs(LOAD_TIMEOUT_SECS),
        &mut load_task,
    )
    .await
    {
        match join {
            Ok(result) => result.context("failed to create recognizer"),
            Err(err) => {
                clear_placeholder_and_refresh(app, generation);
                return Err(err).context("recognizer load task failed");
            }
        }
    } else {
        // 超时不抛弃后台线程：分离等待其结束再丢弃句柄，避免阻塞线程泄漏识别器内存
        tokio::spawn(async move {
            let _ = load_task.await;
        });
        clear_placeholder_and_refresh(app, generation);
        anyhow::bail!("recognizer load timed out after {LOAD_TIMEOUT_SECS}s");
    };
    let recognizer = match load_outcome {
        Ok(recognizer) => recognizer,
        // 加载失败清占位：否则快照永远停在 `Starting`，前端切模型与启动按钮持续被禁
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let load_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut guard = lock_service();
    // 只认同代占位：期间被停止重起（新代际）则丢弃本次句柄，不覆盖新服务
    if let Some(service) = guard.as_mut()
        && service.generation == generation
    {
        service.load_ms = load_ms;
        if let ServiceBackend::Internal {
            recognizer: slot, ..
        } = &mut service.backend
        {
            *slot = Some(recognizer);
        }
    }
    drop(guard);
    // 启动成功才开始监听语音、快捷词库与指令快捷键：注册存量组合，失败只记日志，
    // 前端在启动结算后经 `is_shortcut_registered` 自行提示换组合
    crate::cores::shortcut::set_voice_active(app, true);
    crate::cores::shortcut::set_quick_lexicon_active(app, true);
    crate::cores::shortcut::set_directive_active(app, true);
    crate::features::indicator::on_service_started(app);
    crate::cores::tray::refresh_menu(app);
    Ok(())
}

/// 启动服务；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn start(_app: &tauri::AppHandle, _model_id: &str) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("asr service is not supported on mobile"))
}

/// 停止服务：释放识别器占用的内存（内部模式）或查杀外部服务进程，并解绑语音、
/// 快捷词库与指令快捷键；未运行视为成功（幂等）
///
/// 同时置位转写取消：等待中的转写提前以取消结算，不再空等解码完成
pub fn stop(app: &tauri::AppHandle) {
    request_cancel_transcription();
    crate::cores::supervised_child::kill_child();
    *lock_service() = None;
    crate::cores::shortcut::set_voice_active(app, false);
    crate::cores::shortcut::set_quick_lexicon_active(app, false);
    crate::cores::shortcut::set_directive_active(app, false);
    crate::features::indicator::on_service_stopped();
    crate::cores::tray::refresh_menu(app);
}

/// 按服务运行态对账语音快捷键注册：配置更新（改键 / 清空 / 重置）后由命令层调用，
/// 运行中保证存量组合已注册，停止态保证不占用全局按键；注册失败只记日志
pub fn sync_voice_shortcut(app: &tauri::AppHandle) {
    crate::cores::shortcut::set_voice_active(app, lock_service().is_some());
}

/// 按服务运行态对账快捷词库快捷键注册：与语音路同生命周期，调用点与之保持一致
pub fn sync_quick_lexicon_shortcut(app: &tauri::AppHandle) {
    crate::cores::shortcut::set_quick_lexicon_active(app, lock_service().is_some());
}

/// 按服务运行态对账指令快捷键注册：与语音路同生命周期，调用点与之保持一致
pub fn sync_directive_shortcut(app: &tauri::AppHandle) {
    crate::cores::shortcut::set_directive_active(app, lock_service().is_some());
}

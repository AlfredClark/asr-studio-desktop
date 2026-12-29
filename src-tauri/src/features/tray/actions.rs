//! 托盘菜单点击解析与异步动作编排。

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use anyhow::Context as _;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::Ordering;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{AppHandle, Emitter};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::cores::config::{self, ConfigPatch, ShortcutOutput};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::asr::{self, ServiceState};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::audio;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::models;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::TRAY_STATE_CHANGED_EVENT;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::cache::{ACTION_BUSY, load_device_choices, load_model_choices, resolve_selected_model};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::menu::{MENU_DEVICE_PREFIX, MENU_MODEL_PREFIX, MENU_OUTPUT_PREFIX, MENU_SERVICE_TOGGLE};

/// 托盘菜单动作：由菜单 id 解析得到
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    /// 启动 / 关闭服务按当前状态动态切换
    ServiceToggle,
    /// 切换识别模型（运行中自动停旧启新）
    Model(String),
    /// 切换录音设备（录音中拒绝）
    Device(String),
    /// 切换识别结果输出方式
    Output(ShortcutOutput),
}

/// 解析托盘菜单 id；未知 id 返回 `None`
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn parse_menu_action(id: &str) -> Option<MenuAction> {
    if id == MENU_SERVICE_TOGGLE {
        return Some(MenuAction::ServiceToggle);
    }
    if let Some(model_id) = id.strip_prefix(MENU_MODEL_PREFIX) {
        return (!model_id.is_empty()).then(|| MenuAction::Model(model_id.to_owned()));
    }
    if let Some(device_id) = id.strip_prefix(MENU_DEVICE_PREFIX) {
        return (!device_id.is_empty()).then(|| MenuAction::Device(device_id.to_owned()));
    }
    let raw_output = id.strip_prefix(MENU_OUTPUT_PREFIX)?;
    let output = match raw_output {
        "paste" => ShortcutOutput::Paste,
        "clipboard" => ShortcutOutput::Clipboard,
        "ime" => ShortcutOutput::Ime,
        _ => return None,
    };
    Some(MenuAction::Output(output))
}

/// 托盘菜单点击回调：解析 id 并派发到独立异步任务，不阻塞菜单事件线程
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn on_menu_event(app: &AppHandle, id: &str) {
    let Some(action) = parse_menu_action(id) else {
        log::warn!("unhandled tray menu item: {id}");
        return;
    };
    match action {
        MenuAction::ServiceToggle => {
            spawn_service_action(app, |app| async move { toggle_service(&app).await });
        }
        MenuAction::Model(model_id) => spawn_service_action(app, move |app| async move {
            switch_model(&app, &model_id).await
        }),
        MenuAction::Device(device_id) => spawn_device_action(app, device_id),
        MenuAction::Output(output) => spawn_output_action(app, output),
    }
}

/// 派发服务 / 模型动作：防重入失败直接忽略；动作完成后刷新菜单并通知前端
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn spawn_service_action<F, Fut>(app: &AppHandle, run: F)
where
    F: FnOnce(AppHandle) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = anyhow::Result<()>> + Send,
{
    if ACTION_BUSY
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        log::debug!("tray service action ignored while another action is in flight");
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = run(app.clone()).await;
        ACTION_BUSY.store(false, Ordering::Release);
        if let Err(err) = result {
            log::error!("tray service action failed: {err:#}");
        }
        crate::cores::tray::refresh_menu(&app);
        notify_frontend(&app);
    });
}

/// 启动 / 关闭服务：按当前后端状态分流
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn toggle_service(app: &AppHandle) -> anyhow::Result<()> {
    match asr::status().state {
        ServiceState::Running => {
            asr::stop(app);
            Ok(())
        }
        ServiceState::Starting => Ok(()),
        ServiceState::Stopped => start_service_with_selected(app).await,
    }
}

/// 以配置选中模型启动服务；配置为空或失效时回落首个就绪模型并写回配置
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn start_service_with_selected(app: &AppHandle) -> anyhow::Result<()> {
    let config = config::load_config(app);
    let choices = load_model_choices(app);
    let model_id = resolve_selected_model(&config.service_selected_model, &choices)
        .context("no ready model available to start service")?;
    asr::start(app, &model_id).await?;
    if config.service_selected_model.trim() != model_id
        && let Err(err) = config::update(
            app,
            &ConfigPatch {
                service_selected_model: Some(model_id),
                ..ConfigPatch::default()
            },
        )
    {
        log::error!("failed to persist effective model selection: {err:#}");
    }
    Ok(())
}

/// 切换模型：停止态只落盘选中；运行中先停旧再启新，启动失败回滚选中项
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn switch_model(app: &AppHandle, id: &str) -> anyhow::Result<()> {
    let choices = load_model_choices(app);
    anyhow::ensure!(
        choices.iter().any(|choice| choice.id == id),
        "unknown or unready model id"
    );
    let status = asr::status();
    if status.state == ServiceState::Starting {
        return Ok(());
    }
    let config = config::load_config(app);
    let previous_effective = resolve_selected_model(&config.service_selected_model, &choices);
    if config.service_selected_model.trim() != id {
        config::update(
            app,
            &ConfigPatch {
                service_selected_model: Some(id.to_owned()),
                ..ConfigPatch::default()
            },
        )
        .context("failed to persist model selection")?;
    }
    if status.state != ServiceState::Running {
        return Ok(());
    }
    if status.model_id.as_deref() == Some(id) {
        return Ok(());
    }
    asr::stop(app);
    if let Err(err) = asr::start(app, id).await {
        let rollback = previous_effective.unwrap_or_default();
        if let Err(rollback_err) = config::update(
            app,
            &ConfigPatch {
                service_selected_model: Some(rollback),
                ..ConfigPatch::default()
            },
        ) {
            log::error!("failed to roll back tray model selection: {rollback_err:#}");
        }
        return Err(err).context("failed to switch model from tray");
    }
    Ok(())
}

/// 派发设备切换：录音中拒绝、校验设备存在后写配置
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn spawn_device_action(app: &AppHandle, device_id: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = select_device(&app, &device_id) {
            log::error!("tray device action failed: {err:#}");
        }
        crate::cores::tray::refresh_menu(&app);
        notify_frontend(&app);
    });
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn select_device(app: &AppHandle, device_id: &str) -> anyhow::Result<()> {
    if audio::is_recording() {
        log::info!("ignoring tray device switch while recording");
        return Ok(());
    }
    let devices = load_device_choices();
    anyhow::ensure!(
        devices.iter().any(|device| device.id == device_id),
        "unknown audio device id"
    );
    if config::load_config(app).service_selected_device.trim() == device_id {
        return Ok(());
    }
    config::update(
        app,
        &ConfigPatch {
            service_selected_device: Some(device_id.to_owned()),
            ..ConfigPatch::default()
        },
    )?;
    Ok(())
}

/// 派发输出方式切换：直接更新配置
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn spawn_output_action(app: &AppHandle, output: ShortcutOutput) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = select_output(&app, output) {
            log::error!("tray output action failed: {err:#}");
        }
        crate::cores::tray::refresh_menu(&app);
        notify_frontend(&app);
    });
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn select_output(app: &AppHandle, output: ShortcutOutput) -> anyhow::Result<()> {
    if config::load_config(app).shortcut_output == output {
        return Ok(());
    }
    config::update(
        app,
        &ConfigPatch {
            shortcut_output: Some(output),
            ..ConfigPatch::default()
        },
    )?;
    Ok(())
}

/// 通知前端重新水合配置与服务状态；主窗口隐藏时前端仍可据此同步
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn notify_frontend(app: &AppHandle) {
    if let Err(err) = app.emit(TRAY_STATE_CHANGED_EVENT, ()) {
        log::debug!("failed to emit tray state change event: {err:#}");
    }
}

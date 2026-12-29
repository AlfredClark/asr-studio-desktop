//! 托盘菜单构建、结构比较与原地/重建刷新。

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::{Mutex, OnceLock};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::Ordering;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use rust_i18n::t;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuBuilder, MenuItem, MenuItemBuilder, Submenu,
    SubmenuBuilder,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{AppHandle, Wry};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::cores::config::{self, ShortcutOutput};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::asr::{self, ServiceState};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::audio::{self, AudioDevice, DEFAULT_DEVICE_ID};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::cache::{
    ACTION_BUSY, ModelChoice, escape_menu_text, load_device_choices, load_model_choices,
    lock_or_recover, resolve_selected_device, resolve_selected_model,
};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const MENU_SERVICE_TOGGLE: &str = "tray-service-toggle";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const MENU_MODEL_PREFIX: &str = "tray-model:";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const MENU_DEVICE_PREFIX: &str = "tray-device:";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const MENU_OUTPUT_PREFIX: &str = "tray-output:";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const SUBMENU_MODELS_ID: &str = "tray-models";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const SUBMENU_DEVICES_ID: &str = "tray-devices";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub const SUBMENU_OUTPUT_ID: &str = "tray-outputs";

/// 托盘菜单一次刷新所需的数据快照
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct TrayMenuModel {
    pub models: Vec<ModelChoice>,
    pub devices: Vec<AudioDevice>,
    pub selected_model: Option<String>,
    pub selected_device: Option<String>,
    pub status: ServiceState,
    pub recording: bool,
    pub busy: bool,
    pub shortcut_output: ShortcutOutput,
}

/// 菜单结构纯模型：只含模型 / 设备 id 及其顺序，忽略文案、选中、启用、录音等状态
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuStructure {
    pub model_ids: Vec<String>,
    pub device_ids: Vec<String>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl TrayMenuStructure {
    const fn from_ids(model_ids: Vec<String>, device_ids: Vec<String>) -> Self {
        Self {
            model_ids,
            device_ids,
        }
    }

    pub fn from_model(model: &TrayMenuModel) -> Self {
        Self::from_ids(
            model
                .models
                .iter()
                .map(|choice| choice.id.clone())
                .collect(),
            model
                .devices
                .iter()
                .map(|device| device.id.clone())
                .collect(),
        )
    }
}

/// 结构比较结果：集合或顺序不变走原地更新，仅文案 / 选中 / 启用 / 录音变化也走原地更新
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayRefreshMode {
    InPlace,
    Replace,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn decide_tray_refresh(
    previous: Option<&TrayMenuStructure>,
    next: &TrayMenuStructure,
) -> TrayRefreshMode {
    if previous == Some(next) {
        TrayRefreshMode::InPlace
    } else {
        TrayRefreshMode::Replace
    }
}

/// 首建菜单后保留的条目句柄：反复刷新只改文案 / 启用态 / 勾选态，不反复 `set_menu`
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct TrayMenuHandles {
    pub structure: TrayMenuStructure,
    pub toggle: MenuItem<Wry>,
    pub service: MenuItem<Wry>,
    pub quit: MenuItem<Wry>,
    pub models: Submenu<Wry>,
    pub model_items: Vec<(String, CheckMenuItem<Wry>)>,
    pub model_placeholder: Option<MenuItem<Wry>>,
    pub devices: Submenu<Wry>,
    pub device_items: Vec<(String, CheckMenuItem<Wry>)>,
    pub device_placeholder: Option<MenuItem<Wry>>,
    pub outputs: Submenu<Wry>,
    pub output_items: Vec<(ShortcutOutput, CheckMenuItem<Wry>)>,
}

/// 托盘菜单句柄缓存：与 `cores::tray` 的首次 setup 及后续刷新共用
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn menu_handles() -> &'static Mutex<Option<TrayMenuHandles>> {
    static HANDLES: OnceLock<Mutex<Option<TrayMenuHandles>>> = OnceLock::new();
    HANDLES.get_or_init(|| Mutex::new(None))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn load_menu_model(app: &AppHandle) -> TrayMenuModel {
    let config = config::load_config(app);
    let models = load_model_choices(app);
    let devices = load_device_choices();
    let selected_model = resolve_selected_model(&config.service_selected_model, &models);
    let selected_device = resolve_selected_device(&config.service_selected_device, &devices);
    TrayMenuModel {
        models,
        devices,
        selected_model,
        selected_device,
        status: asr::status().state,
        recording: audio::is_recording(),
        busy: ACTION_BUSY.load(Ordering::Acquire),
        shortcut_output: config.shortcut_output,
    }
}

/// 服务启停项文案与启用态：启动中显示“正在启动…”并禁用，运行中显示关闭服务
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn service_item_state(state: ServiceState, busy: bool, has_model: bool) -> (String, bool) {
    match state {
        ServiceState::Starting => (t!("tray.starting_service").to_string(), false),
        ServiceState::Running => (t!("tray.stop_service").to_string(), !busy),
        ServiceState::Stopped => (t!("tray.start_service").to_string(), !busy && has_model),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn output_options() -> [(ShortcutOutput, String); 3] {
    [
        (ShortcutOutput::Paste, t!("tray.output_paste").to_string()),
        (
            ShortcutOutput::Clipboard,
            t!("tray.output_clipboard").to_string(),
        ),
        (ShortcutOutput::Ime, t!("tray.output_ime").to_string()),
    ]
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn device_label(device: &AudioDevice) -> String {
    if device.id == DEFAULT_DEVICE_ID {
        t!("tray.device_system_default").to_string()
    } else {
        escape_menu_text(&device.name)
    }
}

/// 首次创建托盘菜单时保存条目句柄，供后续原地更新
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn build_menu(app: &AppHandle) -> anyhow::Result<Menu<Wry>> {
    let model = load_menu_model(app);
    let (menu, handles) = build_menu_from_model(app, &model)?;
    *lock_or_recover(menu_handles()) = Some(handles);
    Ok(menu)
}

/// 托盘业务菜单刷新回调：条目集合不变时原地更新，仅模型/设备列表变化时重建
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn refresh_menu(app: &AppHandle) -> anyhow::Result<crate::cores::tray::TrayMenuUpdate> {
    let model = load_menu_model(app);
    let structure = TrayMenuStructure::from_model(&model);
    {
        let guard = lock_or_recover(menu_handles());
        if let Some(handles) = guard.as_ref()
            && decide_tray_refresh(Some(&handles.structure), &structure) == TrayRefreshMode::InPlace
        {
            update_menu_handles(handles, &model);
            return Ok(crate::cores::tray::TrayMenuUpdate::InPlace);
        }
    }
    let (menu, handles) = build_menu_from_model(app, &model)?;
    *lock_or_recover(menu_handles()) = Some(handles);
    Ok(crate::cores::tray::TrayMenuUpdate::Replace(menu))
}

/// 原地更新单项失败只记 warning，不中断后续条目刷新
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn warn_menu_item_update(item: &str, field: &str, result: tauri::Result<()>) {
    if let Err(err) = result {
        log::warn!("failed to update tray menu item {item} ({field}): {err:#}");
    }
}

/// 原地刷新全部动态条目：文案、启用态与勾选态；每项独立 best-effort，单项失败继续后续
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn update_menu_handles(handles: &TrayMenuHandles, model: &TrayMenuModel) {
    warn_menu_item_update("toggle", "text", handles.toggle.set_text(t!("tray.toggle")));
    warn_menu_item_update("quit", "text", handles.quit.set_text(t!("tray.quit")));
    let (service_text, service_enabled) =
        service_item_state(model.status, model.busy, model.selected_model.is_some());
    warn_menu_item_update("service", "text", handles.service.set_text(service_text));
    warn_menu_item_update(
        "service",
        "enabled",
        handles.service.set_enabled(service_enabled),
    );

    let transitioning = model.busy || model.status == ServiceState::Starting;
    warn_menu_item_update("models", "text", handles.models.set_text(t!("tray.models")));
    warn_menu_item_update(
        "models",
        "enabled",
        handles
            .models
            .set_enabled(!transitioning && !model.models.is_empty()),
    );
    if let Some(placeholder) = handles.model_placeholder.as_ref() {
        warn_menu_item_update(
            "models-placeholder",
            "text",
            placeholder.set_text(t!("tray.no_models")),
        );
    }
    for ((_, item), choice) in handles.model_items.iter().zip(&model.models) {
        let item_label = format!("model:{}", choice.id);
        warn_menu_item_update(
            &item_label,
            "text",
            item.set_text(escape_menu_text(&choice.display_name)),
        );
        warn_menu_item_update(&item_label, "enabled", item.set_enabled(!transitioning));
        warn_menu_item_update(
            &item_label,
            "checked",
            item.set_checked(model.selected_model.as_deref() == Some(choice.id.as_str())),
        );
    }

    warn_menu_item_update(
        "devices",
        "text",
        handles.devices.set_text(t!("tray.devices")),
    );
    warn_menu_item_update(
        "devices",
        "enabled",
        handles
            .devices
            .set_enabled(!model.recording && !model.devices.is_empty()),
    );
    if let Some(placeholder) = handles.device_placeholder.as_ref() {
        warn_menu_item_update(
            "devices-placeholder",
            "text",
            placeholder.set_text(t!("tray.no_devices")),
        );
    }
    for ((_, item), device) in handles.device_items.iter().zip(&model.devices) {
        let item_label = format!("device:{}", device.id);
        warn_menu_item_update(&item_label, "text", item.set_text(device_label(device)));
        warn_menu_item_update(&item_label, "enabled", item.set_enabled(!model.recording));
        warn_menu_item_update(
            &item_label,
            "checked",
            item.set_checked(model.selected_device.as_deref() == Some(device.id.as_str())),
        );
    }

    warn_menu_item_update(
        "outputs",
        "text",
        handles.outputs.set_text(t!("tray.outputs")),
    );
    let options = output_options();
    for ((_, item), (output, label)) in handles.output_items.iter().zip(options) {
        let item_label = format!("output:{}", output.as_str());
        warn_menu_item_update(&item_label, "text", item.set_text(label));
        warn_menu_item_update(&item_label, "enabled", item.set_enabled(true));
        warn_menu_item_update(
            &item_label,
            "checked",
            item.set_checked(output == model.shortcut_output),
        );
    }
}

/// 首次建菜单或列表结构变化时构建完整菜单，并返回条目句柄
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn build_menu_from_model(
    app: &AppHandle,
    model: &TrayMenuModel,
) -> anyhow::Result<(Menu<Wry>, TrayMenuHandles)> {
    let (service_text, service_enabled) =
        service_item_state(model.status, model.busy, model.selected_model.is_some());
    let service = MenuItemBuilder::with_id(MENU_SERVICE_TOGGLE, service_text)
        .enabled(service_enabled)
        .build(app)?;
    let (models_submenu, model_items, model_placeholder) = build_models_submenu(app, model)?;
    let (devices_submenu, device_items, device_placeholder) = build_devices_submenu(app, model)?;
    let (outputs_submenu, output_items) = build_outputs_submenu(app, model.shortcut_output)?;
    let toggle =
        MenuItemBuilder::with_id(crate::cores::tray::MENU_TOGGLE, t!("tray.toggle")).build(app)?;
    let quit =
        MenuItemBuilder::with_id(crate::cores::tray::MENU_QUIT, t!("tray.quit")).build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&toggle)
        .separator()
        .item(&service)
        .separator()
        .items(&[&models_submenu, &devices_submenu, &outputs_submenu])
        .separator()
        .item(&quit)
        .build()?;
    let handles = TrayMenuHandles {
        structure: TrayMenuStructure::from_model(model),
        toggle,
        service,
        quit,
        models: models_submenu,
        model_items,
        model_placeholder,
        devices: devices_submenu,
        device_items,
        device_placeholder,
        outputs: outputs_submenu,
        output_items,
    };
    Ok((menu, handles))
}

/// 模型二级菜单：就绪模型带勾选当前项；切换中禁用
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(clippy::type_complexity)]
pub fn build_models_submenu(
    app: &AppHandle,
    model: &TrayMenuModel,
) -> anyhow::Result<(
    Submenu<Wry>,
    Vec<(String, CheckMenuItem<Wry>)>,
    Option<MenuItem<Wry>>,
)> {
    let transitioning = model.busy || model.status == ServiceState::Starting;
    let builder = SubmenuBuilder::with_id(app, SUBMENU_MODELS_ID, t!("tray.models"))
        .enabled(!transitioning && !model.models.is_empty());
    if model.models.is_empty() {
        let placeholder = MenuItemBuilder::new(t!("tray.no_models"))
            .enabled(false)
            .build(app)?;
        return Ok((
            builder.item(&placeholder).build()?,
            Vec::new(),
            Some(placeholder),
        ));
    }
    let items: Vec<CheckMenuItem<Wry>> = model
        .models
        .iter()
        .map(|choice| {
            CheckMenuItem::with_id(
                app,
                format!("{MENU_MODEL_PREFIX}{}", choice.id),
                escape_menu_text(&choice.display_name),
                !transitioning,
                model.selected_model.as_deref() == Some(choice.id.as_str()),
                None::<&str>,
            )
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = items
        .iter()
        .map(|item| item as &dyn IsMenuItem<Wry>)
        .collect();
    let submenu = builder.items(&refs).build()?;
    let pairs = model
        .models
        .iter()
        .map(|choice| choice.id.clone())
        .zip(items)
        .collect();
    Ok((submenu, pairs, None))
}

/// 设备二级菜单：录音中整组禁用；当前设备带勾选
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(clippy::type_complexity)]
pub fn build_devices_submenu(
    app: &AppHandle,
    model: &TrayMenuModel,
) -> anyhow::Result<(
    Submenu<Wry>,
    Vec<(String, CheckMenuItem<Wry>)>,
    Option<MenuItem<Wry>>,
)> {
    let builder = SubmenuBuilder::with_id(app, SUBMENU_DEVICES_ID, t!("tray.devices"))
        .enabled(!model.recording && !model.devices.is_empty());
    if model.devices.is_empty() {
        let placeholder = MenuItemBuilder::new(t!("tray.no_devices"))
            .enabled(false)
            .build(app)?;
        return Ok((
            builder.item(&placeholder).build()?,
            Vec::new(),
            Some(placeholder),
        ));
    }
    let items: Vec<CheckMenuItem<Wry>> = model
        .devices
        .iter()
        .map(|device| {
            CheckMenuItem::with_id(
                app,
                format!("{MENU_DEVICE_PREFIX}{}", device.id),
                device_label(device),
                !model.recording,
                model.selected_device.as_deref() == Some(device.id.as_str()),
                None::<&str>,
            )
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = items
        .iter()
        .map(|item| item as &dyn IsMenuItem<Wry>)
        .collect();
    let submenu = builder.items(&refs).build()?;
    let pairs = model
        .devices
        .iter()
        .map(|device| device.id.clone())
        .zip(items)
        .collect();
    Ok((submenu, pairs, None))
}

/// 输出方式二级菜单：三项单选，当前配置带勾选
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(clippy::type_complexity)]
pub fn build_outputs_submenu(
    app: &AppHandle,
    current: ShortcutOutput,
) -> anyhow::Result<(Submenu<Wry>, Vec<(ShortcutOutput, CheckMenuItem<Wry>)>)> {
    let options = output_options();
    let items: Vec<CheckMenuItem<Wry>> = options
        .into_iter()
        .map(|(output, label)| {
            CheckMenuItem::with_id(
                app,
                format!("{MENU_OUTPUT_PREFIX}{}", output.as_str()),
                label,
                true,
                output == current,
                None::<&str>,
            )
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = items
        .iter()
        .map(|item| item as &dyn IsMenuItem<Wry>)
        .collect();
    let submenu = SubmenuBuilder::with_id(app, SUBMENU_OUTPUT_ID, t!("tray.outputs"))
        .items(&refs)
        .build()?;
    let pairs = [
        ShortcutOutput::Paste,
        ShortcutOutput::Clipboard,
        ShortcutOutput::Ime,
    ]
    .into_iter()
    .zip(items)
    .collect();
    Ok((submenu, pairs))
}

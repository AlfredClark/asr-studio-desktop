//! 托盘业务菜单：服务启停、模型 / 录音设备 / 输出方式二级菜单与动作编排。
//!
//! 基础托盘能力由 `cores::tray` 持有，本模块在启动前注册菜单构建与点击回调，
//! 避免 `cores` 反向依赖 `features`。菜单是快照：Linux `StatusNotifierItem` 无可靠的
//! 打开前回调，列表与勾选项在相关事件发生时重建（配置变更、服务状态变化、模型 / 设备
//! 列表变化、录音状态变化、语言切换）；模型与设备列表做进程内缓存，避免刷新时反复扫盘
//! 或打开音频硬件。
//!
//! 动作独立于主窗口运行：服务启停与模型切换在异步运行时执行并防重入；运行中切模型沿用
//! 「自动停旧启新」，失败回滚配置中的选中项；录音中拒绝切换设备。动作完成后向前端发
//! `asr:tray-state-changed` 事件，前端据此重新水合配置与服务状态。

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::collections::HashMap;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::{Mutex, MutexGuard, OnceLock};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use anyhow::Context as _;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use rust_i18n::t;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuBuilder, MenuItem, MenuItemBuilder, Submenu,
    SubmenuBuilder,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{AppHandle, Emitter, Wry};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::cores::config::{self, ConfigPatch, ShortcutOutput};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::asr::{self, ServiceState};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::audio::{self, AudioDevice, DEFAULT_DEVICE_ID};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::models::{self, ModelEntry, ModelStatus};

/// 托盘动作完成后的前端同步事件名：改名需与 `src/libs/hooks/service.svelte.ts` 同步
pub const TRAY_STATE_CHANGED_EVENT: &str = "asr:tray-state-changed";

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MENU_SERVICE_TOGGLE: &str = "tray-service-toggle";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MENU_MODEL_PREFIX: &str = "tray-model:";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MENU_DEVICE_PREFIX: &str = "tray-device:";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MENU_OUTPUT_PREFIX: &str = "tray-output:";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SUBMENU_MODELS_ID: &str = "tray-models";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SUBMENU_DEVICES_ID: &str = "tray-devices";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SUBMENU_OUTPUT_ID: &str = "tray-outputs";

/// 托盘菜单动作：由菜单 id 解析得到
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum MenuAction {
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
fn parse_menu_action(id: &str) -> Option<MenuAction> {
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

/// 托盘模型条目：只保留就绪模型的 id 与展示名
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModelChoice {
    id: String,
    display_name: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModelCache {
    /// 缓存建立时的用户指定目录映射：配置变化后自动失效重扫
    dirs: HashMap<String, String>,
    models: Vec<ModelChoice>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn model_cache() -> &'static Mutex<Option<ModelCache>> {
    static CACHE: OnceLock<Mutex<Option<ModelCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn device_cache() -> &'static Mutex<Option<Vec<AudioDevice>>> {
    static CACHE: OnceLock<Mutex<Option<Vec<AudioDevice>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn lock_or_recover<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(|poison| {
        log::error!("tray cache lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 服务动作防重入：托盘菜单点击与异步启停交错时只允许一个在途动作
#[cfg(not(any(target_os = "android", target_os = "ios")))]
static ACTION_BUSY: AtomicBool = AtomicBool::new(false);

/// 读取就绪模型缓存；用户指定目录变化时自动重扫（模型页写操作由命令侧同步刷新）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn load_model_choices(app: &AppHandle) -> Vec<ModelChoice> {
    let dirs = config::load_custom_model_dirs(app);
    {
        let guard = lock_or_recover(model_cache());
        if let Some(cache) = guard.as_ref()
            && cache.dirs == dirs
        {
            return cache.models.clone();
        }
    }
    let choices: Vec<ModelChoice> = models::list_models(app)
        .into_iter()
        .filter(|entry| entry.status == ModelStatus::Ready)
        .map(|entry| ModelChoice {
            id: entry.id,
            display_name: entry.display_name,
        })
        .collect();
    *lock_or_recover(model_cache()) = Some(ModelCache {
        dirs,
        models: choices.clone(),
    });
    choices
}

/// 读取录音设备缓存；首次访问才枚举硬件，后续刷新菜单复用快照
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn load_device_choices() -> Vec<AudioDevice> {
    {
        let guard = lock_or_recover(device_cache());
        if let Some(cached) = guard.as_ref() {
            return cached.clone();
        }
    }
    let devices = audio::list_input_devices();
    *lock_or_recover(device_cache()) = Some(devices.clone());
    devices
}

/// 同步前端已拉取的就绪模型清单到托盘缓存；内容变化时重建菜单
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn sync_models(app: &AppHandle, entries: &[ModelEntry]) {
    let dirs = config::load_custom_model_dirs(app);
    let choices: Vec<ModelChoice> = entries
        .iter()
        .filter(|entry| entry.status == ModelStatus::Ready)
        .map(|entry| ModelChoice {
            id: entry.id.clone(),
            display_name: entry.display_name.clone(),
        })
        .collect();
    let changed = {
        let mut guard = lock_or_recover(model_cache());
        let changed = guard
            .as_ref()
            .is_none_or(|cache| cache.dirs != dirs || cache.models != choices);
        if changed {
            *guard = Some(ModelCache {
                dirs,
                models: choices,
            });
        }
        changed
    };
    if changed {
        crate::cores::tray::refresh_menu(app);
    }
}

/// 同步前端重新枚举的录音设备到托盘缓存；内容变化时重建菜单
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn sync_devices(app: &AppHandle, devices: &[AudioDevice]) {
    let changed = {
        let mut guard = lock_or_recover(device_cache());
        let changed = guard.as_ref().is_none_or(|cached| cached != devices);
        if changed {
            *guard = Some(devices.to_vec());
        }
        changed
    };
    if changed {
        crate::cores::tray::refresh_menu(app);
    }
}

/// 标记模型列表缓存失效；下一次菜单重建重新扫盘
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn invalidate_models() {
    *lock_or_recover(model_cache()) = None;
}

/// 按配置选中模型解析生效模型：已配置且就绪优先，否则回落首个就绪模型
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn resolve_selected_model(stored: &str, models: &[ModelChoice]) -> Option<String> {
    let stored = stored.trim();
    if !stored.is_empty()
        && let Some(choice) = models.iter().find(|choice| choice.id == stored)
    {
        return Some(choice.id.clone());
    }
    models.first().map(|choice| choice.id.clone())
}

/// 按配置选中设备解析生效设备：已配置且存在优先，否则“系统默认”→物理默认→首个设备
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn resolve_selected_device(stored: &str, devices: &[AudioDevice]) -> Option<String> {
    let stored = stored.trim();
    if !stored.is_empty()
        && let Some(device) = devices.iter().find(|device| device.id == stored)
    {
        return Some(device.id.clone());
    }
    devices
        .iter()
        .find(|device| device.id == DEFAULT_DEVICE_ID)
        .or_else(|| devices.iter().find(|device| device.is_default))
        .or_else(|| devices.first())
        .map(|device| device.id.clone())
}

/// 动态文本进菜单前转义 `&`，避免设备名 / 模型名中的 `&` 被当作助记符
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn escape_menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

/// 托盘菜单一次刷新所需的数据快照
#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct TrayMenuModel {
    models: Vec<ModelChoice>,
    devices: Vec<AudioDevice>,
    selected_model: Option<String>,
    selected_device: Option<String>,
    status: ServiceState,
    recording: bool,
    busy: bool,
    shortcut_output: ShortcutOutput,
}

/// 菜单结构纯模型：只含模型 / 设备 id 及其顺序，忽略文案、选中、启用、录音等状态
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct TrayMenuStructure {
    model_ids: Vec<String>,
    device_ids: Vec<String>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl TrayMenuStructure {
    const fn from_ids(model_ids: Vec<String>, device_ids: Vec<String>) -> Self {
        Self {
            model_ids,
            device_ids,
        }
    }

    fn from_model(model: &TrayMenuModel) -> Self {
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
enum TrayRefreshMode {
    InPlace,
    Replace,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn decide_tray_refresh(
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
struct TrayMenuHandles {
    structure: TrayMenuStructure,
    toggle: MenuItem<Wry>,
    service: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    models: Submenu<Wry>,
    model_items: Vec<(String, CheckMenuItem<Wry>)>,
    model_placeholder: Option<MenuItem<Wry>>,
    devices: Submenu<Wry>,
    device_items: Vec<(String, CheckMenuItem<Wry>)>,
    device_placeholder: Option<MenuItem<Wry>>,
    outputs: Submenu<Wry>,
    output_items: Vec<(ShortcutOutput, CheckMenuItem<Wry>)>,
}

/// 托盘菜单句柄缓存：与 `cores::tray` 的首次 setup 及后续刷新共用
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn menu_handles() -> &'static Mutex<Option<TrayMenuHandles>> {
    static HANDLES: OnceLock<Mutex<Option<TrayMenuHandles>>> = OnceLock::new();
    HANDLES.get_or_init(|| Mutex::new(None))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn load_menu_model(app: &AppHandle) -> TrayMenuModel {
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
fn service_item_state(state: ServiceState, busy: bool, has_model: bool) -> (String, bool) {
    match state {
        ServiceState::Starting => (t!("tray.starting_service").to_string(), false),
        ServiceState::Running => (t!("tray.stop_service").to_string(), !busy),
        ServiceState::Stopped => (t!("tray.start_service").to_string(), !busy && has_model),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn output_options() -> [(ShortcutOutput, String); 3] {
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
fn device_label(device: &AudioDevice) -> String {
    if device.id == DEFAULT_DEVICE_ID {
        t!("tray.device_system_default").to_string()
    } else {
        escape_menu_text(&device.name)
    }
}

/// 首次创建托盘菜单时保存条目句柄，供后续原地更新
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_menu(app: &AppHandle) -> anyhow::Result<Menu<Wry>> {
    let model = load_menu_model(app);
    let (menu, handles) = build_menu_from_model(app, &model)?;
    *lock_or_recover(menu_handles()) = Some(handles);
    Ok(menu)
}

/// 托盘业务菜单刷新回调：条目集合不变时原地更新，仅模型/设备列表变化时重建
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn refresh_menu(app: &AppHandle) -> anyhow::Result<crate::cores::tray::TrayMenuUpdate> {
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
fn warn_menu_item_update(item: &str, field: &str, result: tauri::Result<()>) {
    if let Err(err) = result {
        log::warn!("failed to update tray menu item {item} ({field}): {err:#}");
    }
}

/// 原地刷新全部动态条目：文案、启用态与勾选态；每项独立 best-effort，单项失败继续后续
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn update_menu_handles(handles: &TrayMenuHandles, model: &TrayMenuModel) {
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
fn build_menu_from_model(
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
fn build_models_submenu(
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
fn build_devices_submenu(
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
fn build_outputs_submenu(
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

/// 托盘菜单点击回调：解析 id 并派发到独立异步任务，不阻塞菜单事件线程
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn on_menu_event(app: &AppHandle, id: &str) {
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
fn spawn_service_action<F, Fut>(app: &AppHandle, run: F)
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
fn spawn_device_action(app: &AppHandle, device_id: String) {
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
fn select_device(app: &AppHandle, device_id: &str) -> anyhow::Result<()> {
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
fn spawn_output_action(app: &AppHandle, output: ShortcutOutput) {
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
fn select_output(app: &AppHandle, output: ShortcutOutput) -> anyhow::Result<()> {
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
fn notify_frontend(app: &AppHandle) {
    if let Err(err) = app.emit(TRAY_STATE_CHANGED_EVENT, ()) {
        log::debug!("failed to emit tray state change event: {err:#}");
    }
}

/// 注册托盘业务菜单回调；必须在 `cores::tray::setup` 前调用
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn register_callbacks() {
    crate::cores::tray::register_menu_callbacks(build_menu, refresh_menu, on_menu_event);
}

/// 移动端无系统托盘：以下为空操作，保证跨平台调用点无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn register_callbacks() {}

/// 移动端无系统托盘：以下为空操作，保证跨平台调用点无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn sync_models(_app: &tauri::AppHandle, _entries: &[crate::features::models::ModelEntry]) {}

/// 移动端无系统托盘：以下为空操作，保证跨平台调用点无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn sync_devices(_app: &tauri::AppHandle, _devices: &[crate::features::audio::AudioDevice]) {}

/// 移动端无系统托盘：以下为空操作，保证跨平台调用点无需 `cfg` 分支
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn invalidate_models() {}

#[cfg(test)]
mod tests {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    use super::*;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn device(id: &str, name: &str, is_default: bool) -> AudioDevice {
        AudioDevice {
            id: id.to_owned(),
            name: name.to_owned(),
            is_default,
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn tray_state_event_name_is_stable() {
        // 前端 `service.svelte.ts` 硬编码同一字面量，改名需两端同步
        assert_eq!(TRAY_STATE_CHANGED_EVENT, "asr:tray-state-changed");
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn menu_ids_parse_to_actions() {
        assert_eq!(
            parse_menu_action("tray-service-toggle"),
            Some(MenuAction::ServiceToggle)
        );
        assert_eq!(
            parse_menu_action("tray-model:sense-voice-int8"),
            Some(MenuAction::Model("sense-voice-int8".to_owned()))
        );
        // 设备名允许含冒号，前缀只切第一个冒号且保留完整 id
        assert_eq!(
            parse_menu_action("tray-device:USB Mic: Stereo"),
            Some(MenuAction::Device("USB Mic: Stereo".to_owned()))
        );
        assert_eq!(
            parse_menu_action("tray-output:ime"),
            Some(MenuAction::Output(ShortcutOutput::Ime))
        );
        assert_eq!(
            parse_menu_action("tray-output:clipboard"),
            Some(MenuAction::Output(ShortcutOutput::Clipboard))
        );
        assert_eq!(
            parse_menu_action("tray-output:paste"),
            Some(MenuAction::Output(ShortcutOutput::Paste))
        );
        assert_eq!(parse_menu_action("tray-output:unknown"), None);
        assert_eq!(parse_menu_action("tray-model:"), None);
        assert_eq!(parse_menu_action("tray-device:"), None);
        assert_eq!(parse_menu_action("tray-toggle"), None);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn selected_model_falls_back_to_first_ready() {
        let models = vec![
            ModelChoice {
                id: "a".to_owned(),
                display_name: "Model A".to_owned(),
            },
            ModelChoice {
                id: "b".to_owned(),
                display_name: "Model B".to_owned(),
            },
        ];
        assert_eq!(
            resolve_selected_model("  b  ", &models),
            Some("b".to_owned())
        );
        assert_eq!(
            resolve_selected_model("missing", &models),
            Some("a".to_owned())
        );
        assert_eq!(resolve_selected_model("", &models), Some("a".to_owned()));
        assert_eq!(resolve_selected_model("a", &[]), None);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn selected_device_prefers_configured_then_system_default() {
        let devices = vec![
            device("Mic", "Mic", false),
            device("default", "System default", true),
        ];
        assert_eq!(
            resolve_selected_device("Mic", &devices),
            Some("Mic".to_owned())
        );
        assert_eq!(
            resolve_selected_device("missing", &devices),
            Some("default".to_owned())
        );
        let physical_default = vec![device("A", "A", false), device("B", "B", true)];
        assert_eq!(
            resolve_selected_device("", &physical_default),
            Some("B".to_owned())
        );
        let only_first = vec![device("C", "C", false)];
        assert_eq!(
            resolve_selected_device("", &only_first),
            Some("C".to_owned())
        );
        assert_eq!(resolve_selected_device("", &[]), None);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn menu_text_escapes_ampersand() {
        assert_eq!(escape_menu_text("Mic & Line"), "Mic && Line");
        assert_eq!(escape_menu_text("Mic"), "Mic");
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn menu_model(
        models: &[(&str, &str)],
        devices: &[(&str, &str)],
        selected_model: &str,
        selected_device: &str,
        recording: bool,
    ) -> TrayMenuModel {
        TrayMenuModel {
            models: models
                .iter()
                .map(|(id, name)| ModelChoice {
                    id: (*id).to_owned(),
                    display_name: (*name).to_owned(),
                })
                .collect(),
            devices: devices
                .iter()
                .map(|(id, name)| device(id, name, false))
                .collect(),
            selected_model: Some(selected_model.to_owned()),
            selected_device: Some(selected_device.to_owned()),
            status: ServiceState::Stopped,
            recording,
            busy: false,
            shortcut_output: ShortcutOutput::Clipboard,
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn tray_structure_replaces_only_on_model_or_device_id_list_changes() {
        let base = menu_model(
            &[("m1", "Model A"), ("m2", "Model B")],
            &[("d1", "Mic A"), ("d2", "Mic B")],
            "m1",
            "d1",
            false,
        );
        let base_structure = TrayMenuStructure::from_model(&base);
        assert_eq!(
            decide_tray_refresh(None, &base_structure),
            TrayRefreshMode::Replace
        );

        // 文案、选中、启用、录音、输出方式等状态变化不改结构 → InPlace
        let mut state_changed = menu_model(
            &[("m1", "Renamed A"), ("m2", "Renamed B")],
            &[("d1", "Renamed Mic"), ("d2", "Other Mic")],
            "m2",
            "d2",
            true,
        );
        state_changed.status = ServiceState::Running;
        state_changed.busy = true;
        state_changed.shortcut_output = ShortcutOutput::Paste;
        let state_structure = TrayMenuStructure::from_model(&state_changed);
        assert_eq!(base_structure, state_structure);
        assert_eq!(
            decide_tray_refresh(Some(&base_structure), &state_structure),
            TrayRefreshMode::InPlace
        );

        // 模型 / 设备 id 集合或顺序变化 → Replace
        let reordered_models = menu_model(
            &[("m2", "Model B"), ("m1", "Model A")],
            &[("d1", "Mic A"), ("d2", "Mic B")],
            "m1",
            "d1",
            false,
        );
        assert_eq!(
            decide_tray_refresh(
                Some(&base_structure),
                &TrayMenuStructure::from_model(&reordered_models)
            ),
            TrayRefreshMode::Replace
        );
        let added_model = menu_model(
            &[("m1", "Model A"), ("m2", "Model B"), ("m3", "Model C")],
            &[("d1", "Mic A"), ("d2", "Mic B")],
            "m1",
            "d1",
            false,
        );
        assert_eq!(
            decide_tray_refresh(
                Some(&base_structure),
                &TrayMenuStructure::from_model(&added_model)
            ),
            TrayRefreshMode::Replace
        );
        let removed_device = menu_model(
            &[("m1", "Model A"), ("m2", "Model B")],
            &[("d2", "Mic B")],
            "m1",
            "d1",
            false,
        );
        assert_eq!(
            decide_tray_refresh(
                Some(&base_structure),
                &TrayMenuStructure::from_model(&removed_device)
            ),
            TrayRefreshMode::Replace
        );
        let reordered_devices = menu_model(
            &[("m1", "Model A"), ("m2", "Model B")],
            &[("d2", "Mic B"), ("d1", "Mic A")],
            "m1",
            "d1",
            false,
        );
        assert_eq!(
            decide_tray_refresh(
                Some(&base_structure),
                &TrayMenuStructure::from_model(&reordered_devices)
            ),
            TrayRefreshMode::Replace
        );
    }
}

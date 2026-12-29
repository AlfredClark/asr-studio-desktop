//! 托盘业务菜单门面：菜单缓存、菜单构建刷新与动作编排拆为子模块。
#![allow(unused_imports)]

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod actions;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod cache;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod menu;

#[cfg(test)]
mod tests;

/// 托盘动作完成后的前端同步事件名：改名需与 `src/libs/hooks/service.svelte.ts` 同步
pub const TRAY_STATE_CHANGED_EVENT: &str = "asr:tray-state-changed";

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use actions::{
    MenuAction, notify_frontend, on_menu_event, parse_menu_action, select_device, select_output,
    spawn_device_action, spawn_output_action, spawn_service_action,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use cache::{
    ACTION_BUSY, ModelCache, ModelChoice, device_cache, escape_menu_text, invalidate_models,
    load_device_choices, load_model_choices, lock_or_recover, model_cache, resolve_selected_device,
    resolve_selected_model, sync_devices, sync_models,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use menu::{
    MENU_DEVICE_PREFIX, MENU_MODEL_PREFIX, MENU_OUTPUT_PREFIX, MENU_SERVICE_TOGGLE,
    SUBMENU_DEVICES_ID, SUBMENU_MODELS_ID, SUBMENU_OUTPUT_ID, TrayMenuHandles, TrayMenuModel,
    TrayMenuStructure, TrayRefreshMode, build_devices_submenu, build_menu, build_menu_from_model,
    build_models_submenu, build_outputs_submenu, decide_tray_refresh, device_label,
    load_menu_model, menu_handles, output_options, refresh_menu, service_item_state,
    update_menu_handles, warn_menu_item_update,
};

/// 注册托盘业务菜单回调；必须在 `cores::tray::setup` 前调用
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn register_callbacks() {
    crate::cores::tray::register_menu_callbacks(
        menu::build_menu,
        menu::refresh_menu,
        actions::on_menu_event,
    );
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

//! 托盘模型/设备缓存与选中项解析。

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::collections::HashMap;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::{Mutex, MutexGuard, OnceLock};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::AppHandle;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::cores::config;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::audio::{self, AudioDevice, DEFAULT_DEVICE_ID};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::features::models::{self, ModelEntry, ModelStatus};

/// 托盘模型条目：只保留就绪模型的 id 与展示名
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    pub id: String,
    pub display_name: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCache {
    /// 缓存建立时的用户指定目录映射：配置变化后自动失效重扫
    pub dirs: HashMap<String, String>,
    pub models: Vec<ModelChoice>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn model_cache() -> &'static Mutex<Option<ModelCache>> {
    static CACHE: OnceLock<Mutex<Option<ModelCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn device_cache() -> &'static Mutex<Option<Vec<AudioDevice>>> {
    static CACHE: OnceLock<Mutex<Option<Vec<AudioDevice>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn lock_or_recover<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(|poison| {
        log::error!("tray cache lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 服务动作防重入：托盘菜单点击与异步启停交错时只允许一个在途动作
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub static ACTION_BUSY: AtomicBool = AtomicBool::new(false);

/// 读取就绪模型缓存；用户指定目录变化时自动重扫（模型页写操作由命令侧同步刷新）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn load_model_choices(app: &AppHandle) -> Vec<ModelChoice> {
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
pub fn load_device_choices() -> Vec<AudioDevice> {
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
pub fn resolve_selected_model(stored: &str, models: &[ModelChoice]) -> Option<String> {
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
pub fn resolve_selected_device(stored: &str, devices: &[AudioDevice]) -> Option<String> {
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
pub fn escape_menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

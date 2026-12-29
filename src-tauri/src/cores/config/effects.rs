//! 配置启动装配、写锁入口与运行时副作用（语言 / 自启 / 托盘 / 窗口）。

use std::collections::HashMap;

use anyhow::Context;

use super::cache::{
    clamp_indicator_margin, clamp_indicator_opacity, set_indicator_accent_cached,
    set_indicator_border_cached, set_indicator_margin_cached, set_indicator_opacity_cached,
    set_indicator_position_cached, set_indicator_shape_cached, set_indicator_theme_cached,
    set_quick_lexicon_notice_duration_ms_cached, set_show_directive_notice_cached,
    set_show_quick_lexicon_notice_cached, set_show_recording_indicator_cached,
};
use super::keys::STORE_FILE;
use super::migrate::{detect_locale, migrate, migrate_inner};
use super::store::{apply_patch, load_config, load_locale, lock_config, open_config_store};
use super::types::{
    AsrLanguage, CloseBehavior, Config, ConfigPatch, NumberConversion, PasteShortcut, ServiceMode,
    ServiceProvider, ShortcutOutput, default_indicator_accent, default_indicator_border,
    default_indicator_margin, default_indicator_opacity, default_indicator_position,
    default_indicator_shape, default_indicator_theme, default_pinyin_correction_apply,
    default_quick_lexicon_group, default_quick_lexicon_notice_duration_ms, default_service_port,
    default_show_directive_notice, default_show_quick_lexicon_notice,
    default_show_recording_indicator, default_tray_enabled,
};
use crate::cores::locale::Locale;

pub fn setup(app: &tauri::App) {
    let handle = app.handle();
    migrate(handle);
    let locale = load_locale(handle).unwrap_or_else(|| {
        let detected = detect_locale();
        if let Err(err) = save_locale(handle, detected) {
            log::warn!("failed to persist detected locale: {err:#}");
        }
        detected
    });
    // 启动无 `before` 可比，直接经统一的语言应用入口生效，避免与更新路径分叉
    // `store` 打不开时 `load_locale` 回落 `None`，此处用探测值仅设运行时、不覆盖用户存量
    // （`save_locale` 失败只记日志，待存储恢复后下次启动再落盘）
    apply_locale(locale);
    // 存储不可用时跳过自启 enforcement：此时 `load_config` 全回落默认值，
    // 若按 `false` 执行会误关用户自启；只记日志，待恢复后下次启动按盘纠正
    if open_config_store(app.handle()).is_err() {
        log::warn!("skipping autostart enforcement and window restore: {STORE_FILE} unavailable");
        // 窗口初始不可见，任何提前返回前必须显示，否则应用永久黑屏
        show_windows(handle);
        return;
    }
    // 开机自启以后端配置为权威，外部删改后重启自动修复；失败只记日志，不阻断启动
    if let Err(err) = sync_autostart(handle, load_config(handle).auto_start) {
        log::warn!("failed to enforce autostart state: {err:#}");
    }
    // 记住窗口开启时恢复上次几何；关闭时插件已跳过自动恢复，窗口按默认配置打开
    // 窗口初始不可见（`tauri.conf.json` 的 `visible: false` 防恢复闪烁），此处统一显示
    if load_config(handle).remember_window {
        restore_windows(handle);
    }
    show_windows(handle);
}

/// 仅显示主窗口；其余窗口由各自流程管理，此处不碰（恢复也只针对 `main`，见 `restore_windows`）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn show_windows(app: &tauri::AppHandle) {
    use tauri::Manager;

    for (label, window) in app.webview_windows() {
        if label != "main" {
            continue;
        }
        if let Err(err) = window.show() {
            log::warn!("failed to show window {label}: {err:#}");
        }
    }
}

/// 仅显示主窗口；恢复流程依赖此调用，失败只记日志（窗口已存在，仅可见性受影响）
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) fn show_windows(_app: &tauri::AppHandle) {}

/// 仅恢复主窗口状态；插件已跳过 `main` 的启动自动恢复，其余窗口无视用户开关照常由插件恢复，
/// 此处不碰它们。关闭记住窗口开关不删除已存快照（插件无公开清理接口），重开后恢复陈旧几何
/// 为已知残留，接受此行为。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn restore_windows(app: &tauri::AppHandle) {
    use tauri::Manager;
    use tauri_plugin_window_state::{StateFlags, WindowExt};

    for (label, window) in app.webview_windows() {
        if label != "main" {
            continue;
        }
        if let Err(err) = window.restore_state(StateFlags::all()) {
            log::warn!("failed to restore window {label}: {err:#}");
        }
    }
}

/// 仅恢复主窗口状态；插件已跳过 `main` 的启动自动恢复，其余窗口无视用户开关照常由插件恢复，
/// 此处不碰它们。关闭记住窗口开关不删除已存快照（插件无公开清理接口），重开后恢复陈旧几何
/// 为已知残留，接受此行为。
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) fn restore_windows(_app: &tauri::AppHandle) {}

pub fn update(app: &tauri::AppHandle, patch: &ConfigPatch) -> anyhow::Result<Config> {
    // 串行化并发更新；`store` 打不开时直接失败，避免基于陈旧 `before` 做自启决策
    let _guard = lock_config();
    if open_config_store(app).is_err() {
        anyhow::bail!("failed to open {STORE_FILE}: store unavailable");
    }
    // 幂等迁移：保证任何写入前磁盘已升到当前版本，不依赖调用方先调 `migrate`
    migrate_inner(app);
    let before = load_config(app);
    // 跨键规整先于一切副作用与落盘：规整后的补丁即生效值，写后值直接返回给前端
    let patch = coerce_patch(&before, patch);
    // 写入校验先于一切副作用与落盘：非法补丁直接失败，错误前置到调用方
    validate_service_server_path(&patch)?;
    if let Some(target) = wants_autostart_sync(&patch, before.auto_start) {
        sync_autostart(app, target)?;
    }
    if let Err(err) = apply_patch(app, &patch) {
        // 落盘失败时把已翻转的操作系统自启状态回滚，避免 OS≠盘≠内存
        if wants_autostart_sync(&patch, before.auto_start).is_some()
            && let Err(rollback_err) = sync_autostart(app, before.auto_start)
        {
            log::error!("failed to roll back autostart state: {rollback_err:#}");
        }
        return Err(err).context("failed to persist config patch");
    }
    let after = load_config(app);
    apply_runtime_effects(app, &before, &after);
    Ok(after)
}

/// 服务程序路径的写入校验：空串表示未指定（允许清空），非空必须为绝对路径；
///
/// 相对路径按进程工作目录解析，桌面应用的工作目录不稳定，落盘即埋雷；
/// 与用户指定模型目录（`set_custom_model_dir`）同口径，报错前置到设置页。
pub(super) fn validate_service_server_path(patch: &ConfigPatch) -> anyhow::Result<()> {
    let Some(raw) = patch.service_server_path.as_deref() else {
        return Ok(());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || std::path::Path::new(trimmed).is_absolute() {
        return Ok(());
    }
    anyhow::bail!("service server path must be an absolute path")
}

/// 跨键规整补丁：托盘关闭时“最小化到托盘”无处可去，一律回落弹窗提示并写盘，
/// 前端靠写后返回值自动回滚 UI，无需另写补偿逻辑。纯函数，便于单测回滚分支。
pub(super) fn coerce_patch(before: &Config, patch: &ConfigPatch) -> ConfigPatch {
    let mut coerced = patch.clone();
    let tray_enabled = patch.tray_enabled.unwrap_or(before.tray_enabled);
    let behavior = patch.close_behavior.unwrap_or(before.close_behavior);
    if !tray_enabled && behavior == CloseBehavior::MinimizeToTray {
        coerced.close_behavior = Some(CloseBehavior::Prompt);
    }
    if let Some(margin) = patch.indicator_margin {
        coerced.indicator_margin = Some(clamp_indicator_margin(margin));
    }
    if let Some(opacity) = patch.indicator_opacity {
        coerced.indicator_opacity = Some(clamp_indicator_opacity(opacity));
    }
    coerced
}

/// 本次补丁是否要求变更操作系统自启状态；纯函数，便于单测决策分支
pub(super) fn wants_autostart_sync(patch: &ConfigPatch, current: bool) -> Option<bool> {
    patch.auto_start.filter(|target| *target != current)
}

/// 把开机自启状态同步到操作系统；移动端无此依赖，直接视为成功
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn sync_autostart(app: &tauri::AppHandle, enabled: bool) -> anyhow::Result<()> {
    use tauri_plugin_autostart::ManagerExt;

    let manager = app.autolaunch();
    if enabled {
        manager.enable()
    } else {
        manager.disable()
    }
    .map_err(|err| anyhow::anyhow!("failed to sync autostart to {enabled}: {err:#}"))?;
    Ok(())
}

/// 把开机自启状态同步到操作系统；移动端无此依赖，直接视为成功
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) fn sync_autostart(_app: &tauri::AppHandle, _enabled: bool) -> anyhow::Result<()> {
    Ok(())
}

/// 重置全部已知配置项为默认值；未知键保留（容错解析本就忽略它们，不做清理）
pub fn reset(app: &tauri::AppHandle) -> anyhow::Result<Config> {
    update(app, &reset_patch())
}

/// 指定 / 取消指定某模型的用户目录：读-改整包写（经 `update` 持写锁串行化），仅解绑不碰文件；
/// 路径 trim 后为空视为清除；非空时必须为绝对路径（存在性不校验，缺失按 `Missing` 处理）
pub fn set_custom_model_dir(
    app: &tauri::AppHandle,
    id: &str,
    path: Option<&str>,
) -> anyhow::Result<Config> {
    let trimmed = path.map(str::trim).filter(|dir| !dir.is_empty());
    if trimmed.is_some_and(|dir| !std::path::Path::new(dir).is_absolute()) {
        anyhow::bail!("custom model dir must be an absolute path");
    }
    let mut dirs = load_config(app).custom_model_dirs;
    match trimmed {
        Some(dir) => {
            dirs.insert(id.to_owned(), dir.to_owned());
        }
        None => {
            dirs.remove(id);
        }
    }
    update(
        app,
        &ConfigPatch {
            custom_model_dirs: Some(dirs),
            ..ConfigPatch::default()
        },
    )
}

/// 重置所用的补丁：必须覆盖全部已知键，新增配置项时同步
/// （`reset_covers_every_known_key` 测试会拦截遗漏）
pub(super) fn reset_patch() -> ConfigPatch {
    ConfigPatch {
        locale: Some(Locale::default()),
        auto_start: Some(false),
        remember_window: Some(false),
        auto_check_update: Some(false),
        tray_enabled: Some(default_tray_enabled()),
        show_recording_indicator: Some(default_show_recording_indicator()),
        indicator_position: Some(default_indicator_position()),
        indicator_margin: Some(default_indicator_margin()),
        indicator_accent: Some(default_indicator_accent()),
        indicator_opacity: Some(default_indicator_opacity()),
        indicator_shape: Some(default_indicator_shape()),
        indicator_theme: Some(default_indicator_theme()),
        indicator_border: Some(default_indicator_border()),
        close_behavior: Some(CloseBehavior::default()),
        shortcut_quick_open: Some(String::new()),
        shortcut_voice: Some(String::new()),
        shortcut_quick_lexicon: Some(String::new()),
        shortcut_directive: Some(String::new()),
        quick_lexicon_group: Some(default_quick_lexicon_group()),
        show_quick_lexicon_notice: Some(default_show_quick_lexicon_notice()),
        quick_lexicon_notice_duration_ms: Some(default_quick_lexicon_notice_duration_ms()),
        show_directive_notice: Some(default_show_directive_notice()),
        shortcut_output: Some(ShortcutOutput::default()),
        shortcut_paste_restore: Some(false),
        shortcut_paste_shortcut: Some(PasteShortcut::default()),
        custom_model_dirs: Some(HashMap::new()),
        active_lexicon_groups: Some(Vec::new()),
        strip_trailing_punct: Some(String::new()),
        number_conversion: Some(NumberConversion::default()),
        pinyin_correction_enabled: Some(false),
        pinyin_correction_rules: Some(Vec::new()),
        pinyin_correction_apply_recognition: Some(default_pinyin_correction_apply()),
        pinyin_correction_apply_directive: Some(default_pinyin_correction_apply()),
        asr_language: Some(AsrLanguage::default()),
        service_mode: Some(ServiceMode::default()),
        service_selected_model: Some(String::new()),
        service_selected_device: Some(String::new()),
        service_server_path: Some(String::new()),
        service_port: Some(default_service_port()),
        service_threads: Some(0),
        service_provider: Some(ServiceProvider::default()),
    }
}

/// 写入界面语言并立即落盘（启动探测落库路径，同样持写锁防与并发更新交错）
pub(super) fn save_locale(app: &tauri::AppHandle, locale: Locale) -> anyhow::Result<()> {
    let _guard = lock_config();
    apply_patch(
        app,
        &ConfigPatch {
            locale: Some(locale),
            ..ConfigPatch::default()
        },
    )
}

/// 写后副作用：仅对发生变化的字段生效，避免无谓的全局状态切换
pub(super) fn apply_runtime_effects(app: &tauri::AppHandle, before: &Config, after: &Config) {
    set_show_recording_indicator_cached(after.show_recording_indicator);
    set_show_quick_lexicon_notice_cached(after.show_quick_lexicon_notice);
    set_show_directive_notice_cached(after.show_directive_notice);
    set_quick_lexicon_notice_duration_ms_cached(after.quick_lexicon_notice_duration_ms);
    set_indicator_position_cached(after.indicator_position);
    set_indicator_margin_cached(after.indicator_margin);
    set_indicator_accent_cached(after.indicator_accent);
    set_indicator_opacity_cached(after.indicator_opacity);
    set_indicator_shape_cached(after.indicator_shape);
    set_indicator_theme_cached(after.indicator_theme);
    set_indicator_border_cached(after.indicator_border);
    let locale_changed = needs_locale_apply(before, after);
    if locale_changed {
        apply_locale(after.locale);
    }
    if before.tray_enabled != after.tray_enabled {
        crate::cores::tray::set_visible(app, after.tray_enabled);
    }
    let tray_menu_changed = locale_changed
        || before.tray_enabled != after.tray_enabled
        || before.shortcut_output != after.shortcut_output
        || before.service_selected_model != after.service_selected_model
        || before.service_selected_device != after.service_selected_device
        || before.custom_model_dirs != after.custom_model_dirs;
    if tray_menu_changed {
        // 托盘菜单文案与当前选项跟随运行时语言/配置变化，重建快照（托盘不存在时内部跳过）
        crate::cores::tray::refresh_menu(app);
    }
    if crate::cores::shortcut::should_switch(
        &before.shortcut_quick_open,
        &after.shortcut_quick_open,
    ) {
        // 只切快速打开；语音路注册与服务运行态同生命周期，
        // 由 `features::asr` 在启停时与命令层在配置更新后经 `sync_voice_shortcut` 对账
        crate::cores::shortcut::apply(app, before, after);
    }
}

/// 运行时语言的唯一应用入口：启动与更新两条路径共用，避免直接散调 `set_locale`
pub(super) fn apply_locale(locale: Locale) {
    rust_i18n::set_locale(locale.as_str());
}

/// 语言是否需要重新应用到运行时
pub(super) fn needs_locale_apply(before: &Config, after: &Config) -> bool {
    before.locale != after.locale
}

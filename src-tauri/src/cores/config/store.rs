//! 配置读写：逐键加载、写入清单、序列化与 store 持久化。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::Context;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};
use tauri::Runtime;
use tauri_plugin_store::{Store, StoreExt};

use super::cache::{clamp_indicator_margin, clamp_indicator_opacity};
use super::keys::{
    CONFIG_KEY_ORDER, KEY_ACTIVE_LEXICON_GROUPS, KEY_ASR_LANGUAGE, KEY_AUTO_CHECK_UPDATE,
    KEY_AUTO_START, KEY_CLOSE_BEHAVIOR, KEY_CUSTOM_MODEL_DIRS, KEY_INDICATOR_ACCENT,
    KEY_INDICATOR_BORDER, KEY_INDICATOR_MARGIN, KEY_INDICATOR_OPACITY, KEY_INDICATOR_POSITION,
    KEY_INDICATOR_SHAPE, KEY_INDICATOR_THEME, KEY_LOCALE, KEY_NUMBER_CONVERSION,
    KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE, KEY_PINYIN_CORRECTION_APPLY_RECOGNITION,
    KEY_PINYIN_CORRECTION_ENABLED, KEY_PINYIN_CORRECTION_RULES, KEY_QUICK_LEXICON_GROUP,
    KEY_QUICK_LEXICON_NOTICE_DURATION_MS, KEY_REMEMBER_WINDOW, KEY_SCHEMA_VERSION,
    KEY_SERVICE_MODE, KEY_SERVICE_PORT, KEY_SERVICE_PROVIDER, KEY_SERVICE_SELECTED_DEVICE,
    KEY_SERVICE_SELECTED_MODEL, KEY_SERVICE_SERVER_PATH, KEY_SERVICE_THREADS,
    KEY_SHORTCUT_DIRECTIVE, KEY_SHORTCUT_OUTPUT, KEY_SHORTCUT_PASTE_RESTORE,
    KEY_SHORTCUT_PASTE_SHORTCUT, KEY_SHORTCUT_QUICK_LEXICON, KEY_SHORTCUT_QUICK_OPEN,
    KEY_SHORTCUT_VOICE, KEY_SHOW_DIRECTIVE_NOTICE, KEY_SHOW_QUICK_LEXICON_NOTICE,
    KEY_SHOW_RECORDING_INDICATOR, KEY_STRIP_TRAILING_PUNCT, KEY_TRAY_ENABLED, STORE_FILE,
};
use super::migrate::CURRENT_SCHEMA_VERSION;
use super::schema::{
    normalize_punct_set, parse_active_lexicon_groups, parse_asr_language, parse_custom_model_dirs,
    parse_indicator_accent, parse_indicator_margin, parse_indicator_opacity,
    parse_indicator_position, parse_indicator_shape, parse_indicator_theme,
    parse_pinyin_correction_rules, parse_quick_lexicon_notice_duration_ms, parse_schema_version,
    parse_service_mode, parse_service_port, parse_service_provider, parse_service_server_path,
    parse_service_threads, parse_trimmed_string,
};
use super::types::{
    AsrLanguage, CloseBehavior, Config, ConfigPatch, IndicatorAccent, IndicatorPosition,
    IndicatorShape, IndicatorTheme, NumberConversion, PasteShortcut, ServiceMode, ServiceProvider,
    ShortcutOutput, default_indicator_border, default_pinyin_correction_apply,
    default_quick_lexicon_group, default_show_directive_notice, default_show_quick_lexicon_notice,
    default_show_recording_indicator, default_tray_enabled, normalize_quick_lexicon_notice_ms,
};
use crate::cores::locale::Locale;

/// 读取完整应用配置；各字段缺失或无法识别时逐项回落默认值（无落盘副作用）
pub fn load_config(app: &tauri::AppHandle) -> Config {
    Config {
        locale: load_locale(app).unwrap_or_default(),
        auto_start: load_auto_start(app),
        remember_window: load_remember_window(app),
        auto_check_update: load_auto_check_update(app),
        tray_enabled: load_tray_enabled(app),
        show_recording_indicator: load_show_recording_indicator(app),
        indicator_position: load_indicator_position(app),
        indicator_margin: load_indicator_margin(app),
        indicator_accent: load_indicator_accent(app),
        indicator_opacity: load_indicator_opacity(app),
        indicator_shape: load_indicator_shape(app),
        indicator_theme: load_indicator_theme(app),
        indicator_border: load_indicator_border(app),
        close_behavior: load_close_behavior(app),
        shortcut_quick_open: load_shortcut_quick_open(app),
        shortcut_voice: load_shortcut_voice(app),
        shortcut_quick_lexicon: load_shortcut_quick_lexicon(app),
        shortcut_directive: load_shortcut_directive(app),
        quick_lexicon_group: load_quick_lexicon_group(app),
        show_quick_lexicon_notice: load_show_quick_lexicon_notice(app),
        quick_lexicon_notice_duration_ms: load_quick_lexicon_notice_duration_ms(app),
        show_directive_notice: load_show_directive_notice(app),
        shortcut_output: load_shortcut_output(app),
        shortcut_paste_restore: load_shortcut_paste_restore(app),
        shortcut_paste_shortcut: load_shortcut_paste_shortcut(app),
        custom_model_dirs: load_custom_model_dirs(app),
        active_lexicon_groups: load_active_lexicon_groups(app),
        strip_trailing_punct: load_strip_trailing_punct(app),
        number_conversion: load_number_conversion(app),
        pinyin_correction_enabled: load_pinyin_correction_enabled(app),
        pinyin_correction_rules: load_pinyin_correction_rules(app),
        pinyin_correction_apply_recognition: load_pinyin_correction_apply_recognition(app),
        pinyin_correction_apply_directive: load_pinyin_correction_apply_directive(app),
        asr_language: load_asr_language(app),
        service_mode: load_service_mode(app),
        service_selected_model: load_service_selected_model(app),
        service_selected_device: load_service_selected_device(app),
        service_server_path: load_service_server_path(app),
        service_port: load_service_port(app),
        service_threads: load_service_threads(app),
        service_provider: load_service_provider(app),
        schema_version: load_schema_version(app),
    }
}

/// 读取持久化的界面语言；未设置、类型不符或无法识别时返回 `None`
pub(super) fn load_locale(app: &tauri::AppHandle) -> Option<Locale> {
    read_key(app, KEY_LOCALE)?.as_str().map(Locale::parse)
}

/// 读取持久化的识别语言；未设置、类型不符或无法识别时回落中文
///
/// 服务启动热路径走此单键读取，不拉全量 `load_config`
pub fn load_asr_language(app: &tauri::AppHandle) -> AsrLanguage {
    parse_asr_language(read_key(app, KEY_ASR_LANGUAGE).as_ref())
}

/// 读取持久化的开机自启；未设置或类型不符时回落默认值（`false`）
pub(super) fn load_auto_start(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_AUTO_START)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的记住窗口状态；未设置或类型不符时回落默认值（`false`）
pub(super) fn load_remember_window(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_REMEMBER_WINDOW)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的自动检查更新；未设置或类型不符时回落默认值（`false`）
pub(super) fn load_auto_check_update(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_AUTO_CHECK_UPDATE)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的系统托盘开关；未设置或类型不符时回落默认值（`true`）
pub(super) fn load_tray_enabled(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_TRAY_ENABLED)
        .and_then(|value| value.as_bool())
        .unwrap_or(default_tray_enabled())
}

/// 读取持久化的录制/识别悬浮指示开关；未设置或类型不符时回落默认值（`true`）
pub fn load_show_recording_indicator(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_SHOW_RECORDING_INDICATOR)
        .and_then(|value| value.as_bool())
        .unwrap_or(default_show_recording_indicator())
}

/// 读取持久化的悬浮指示位置；未设置、类型不符或未知标签回落下方
pub fn load_indicator_position(app: &tauri::AppHandle) -> IndicatorPosition {
    parse_indicator_position(read_key(app, KEY_INDICATOR_POSITION).as_ref())
}

/// 读取持久化的悬浮指示间距；未设置或类型不符回落默认，数值夹紧到 0..=256
pub fn load_indicator_margin(app: &tauri::AppHandle) -> u16 {
    parse_indicator_margin(read_key(app, KEY_INDICATOR_MARGIN).as_ref())
}

/// 读取持久化的悬浮指示强调色；未设置、类型不符或未知标签回落信号红
pub fn load_indicator_accent(app: &tauri::AppHandle) -> IndicatorAccent {
    parse_indicator_accent(read_key(app, KEY_INDICATOR_ACCENT).as_ref())
}

/// 读取持久化的悬浮指示背景不透明度；未设置或类型不符回落默认，数值夹紧到 25..=100
pub fn load_indicator_opacity(app: &tauri::AppHandle) -> u8 {
    parse_indicator_opacity(read_key(app, KEY_INDICATOR_OPACITY).as_ref())
}

/// 读取持久化的悬浮指示圆角形态；未设置、类型不符或未知标签回落胶囊
pub fn load_indicator_shape(app: &tauri::AppHandle) -> IndicatorShape {
    parse_indicator_shape(read_key(app, KEY_INDICATOR_SHAPE).as_ref())
}

/// 读取持久化的悬浮指示主题；未设置、类型不符或未知标签回落深色
pub fn load_indicator_theme(app: &tauri::AppHandle) -> IndicatorTheme {
    parse_indicator_theme(read_key(app, KEY_INDICATOR_THEME).as_ref())
}

/// 读取持久化的悬浮指示描边开关；未设置或类型不符回落开启（`true`）
pub fn load_indicator_border(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_INDICATOR_BORDER)
        .and_then(|value| value.as_bool())
        .unwrap_or(default_indicator_border())
}

/// 读取持久化的关闭窗口行为；未设置、类型不符或无法识别时回落弹窗提示
pub(super) fn load_close_behavior(app: &tauri::AppHandle) -> CloseBehavior {
    read_key(app, KEY_CLOSE_BEHAVIOR)
        .and_then(|value| value.as_str().map(CloseBehavior::parse))
        .unwrap_or_default()
}

/// 读取持久化的快速打开快捷键；未设置或类型不符时回落空字符串（禁用）
pub fn load_shortcut_quick_open(app: &tauri::AppHandle) -> String {
    read_key(app, KEY_SHORTCUT_QUICK_OPEN)
        .and_then(|value| value.as_str().map(str::trim).map(str::to_owned))
        .unwrap_or_default()
}

/// 读取持久化的语音识别快捷键；未设置或类型不符时回落空字符串（禁用）
pub fn load_shortcut_voice(app: &tauri::AppHandle) -> String {
    read_key(app, KEY_SHORTCUT_VOICE)
        .and_then(|value| value.as_str().map(str::trim).map(str::to_owned))
        .unwrap_or_default()
}

/// 读取持久化的快捷词库快捷键；未设置或类型不符时回落空字符串（禁用）
pub fn load_shortcut_quick_lexicon(app: &tauri::AppHandle) -> String {
    read_key(app, KEY_SHORTCUT_QUICK_LEXICON)
        .and_then(|value| value.as_str().map(str::trim).map(str::to_owned))
        .unwrap_or_default()
}

/// 读取持久化的指令快捷键；未设置或类型不符时回落空字符串（禁用）
pub fn load_shortcut_directive(app: &tauri::AppHandle) -> String {
    read_key(app, KEY_SHORTCUT_DIRECTIVE)
        .and_then(|value| value.as_str().map(str::trim).map(str::to_owned))
        .unwrap_or_default()
}

/// 读取持久化的快捷词库目标分组；未设置、空白或类型不符时回落全局分组
pub fn load_quick_lexicon_group(app: &tauri::AppHandle) -> String {
    read_key(app, KEY_QUICK_LEXICON_GROUP)
        .and_then(|value| {
            value
                .as_str()
                .map(str::trim)
                .filter(|group| !group.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(default_quick_lexicon_group)
}

/// 读取持久化的快捷词库收录提醒开关；未设置或类型不符时回落默认值（`true`）
pub fn load_show_quick_lexicon_notice(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_SHOW_QUICK_LEXICON_NOTICE)
        .and_then(|value| value.as_bool())
        .unwrap_or(default_show_quick_lexicon_notice())
}

/// 读取持久化的快捷词库收录提醒时长；未设置、类型不符或越界时归一化到合法档位
pub fn load_quick_lexicon_notice_duration_ms(app: &tauri::AppHandle) -> u16 {
    parse_quick_lexicon_notice_duration_ms(
        read_key(app, KEY_QUICK_LEXICON_NOTICE_DURATION_MS).as_ref(),
    )
}

/// 读取持久化的指令执行提醒开关；未设置或类型不符时回落默认值（`true`）
pub fn load_show_directive_notice(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_SHOW_DIRECTIVE_NOTICE)
        .and_then(|value| value.as_bool())
        .unwrap_or(default_show_directive_notice())
}

/// 读取持久化的输出方式；未设置回落默认（粘贴），类型不符或无法识别回落剪贴板
pub(super) fn load_shortcut_output(app: &tauri::AppHandle) -> ShortcutOutput {
    read_key(app, KEY_SHORTCUT_OUTPUT).map_or_else(ShortcutOutput::default, |value| {
        value
            .as_str()
            .map_or(ShortcutOutput::Clipboard, ShortcutOutput::parse)
    })
}

/// 读取持久化的粘贴恢复开关；未设置或类型不符时回落 `false`（保持覆盖）
pub(super) fn load_shortcut_paste_restore(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_SHORTCUT_PASTE_RESTORE)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的粘贴组合；未设置回落默认，类型不符或无法识别回落默认
pub fn load_shortcut_paste_shortcut(app: &tauri::AppHandle) -> PasteShortcut {
    read_key(app, KEY_SHORTCUT_PASTE_SHORTCUT).map_or_else(PasteShortcut::default, |value| {
        value
            .as_str()
            .map_or_else(PasteShortcut::default, PasteShortcut::parse)
    })
}

/// 读取持久化的用户指定模型目录；未设置或类型不符时回落空映射
///
/// 转写/校验热路径走此单键读取，不拉全量 `load_config`
pub fn load_custom_model_dirs(app: &tauri::AppHandle) -> HashMap<String, String> {
    parse_custom_model_dirs(read_key(app, KEY_CUSTOM_MODEL_DIRS).as_ref())
}

/// 读取持久化的词库生效分组；未设置或类型不符时回落空数组
///
/// 转写热路径（`apply_lexicon`）走此单键读取，不拉全量 `load_config`
pub fn load_active_lexicon_groups(app: &tauri::AppHandle) -> Vec<String> {
    parse_active_lexicon_groups(read_key(app, KEY_ACTIVE_LEXICON_GROUPS).as_ref())
}

/// 读取持久化的句末移除标点集；未设置或类型不符时回落空串（不处理）
///
/// 转写热路径走此单键读取，不拉全量 `load_config`
pub fn load_strip_trailing_punct(app: &tauri::AppHandle) -> String {
    read_key(app, KEY_STRIP_TRAILING_PUNCT)
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// 读取持久化的数字转换；未设置、类型不符或无法识别时回落不转换
///
/// 转写热路径走此单键读取，不拉全量 `load_config`
pub fn load_number_conversion(app: &tauri::AppHandle) -> NumberConversion {
    read_key(app, KEY_NUMBER_CONVERSION).map_or_else(NumberConversion::default, |value| {
        value
            .as_str()
            .map_or_else(NumberConversion::default, NumberConversion::parse)
    })
}

/// 读取持久化的拼音纠正总开关；未设置或类型不符时回落 `false`（关闭）
///
/// 转写热路径（`apply_lexicon` 与指令匹配）走此单键读取，不拉全量 `load_config`
pub fn load_pinyin_correction_enabled(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_PINYIN_CORRECTION_ENABLED)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的拼音纠正选中规则；未设置或类型不符时回落空数组
///
/// 转写热路径（`apply_lexicon`）走此单键读取，不拉全量 `load_config`
pub fn load_pinyin_correction_rules(app: &tauri::AppHandle) -> Vec<String> {
    parse_pinyin_correction_rules(read_key(app, KEY_PINYIN_CORRECTION_RULES).as_ref())
}

/// 读取持久化的拼音纠正识别应用开关；未设置或类型不符时回落 `true`
pub fn load_pinyin_correction_apply_recognition(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_PINYIN_CORRECTION_APPLY_RECOGNITION)
        .and_then(|value| value.as_bool())
        .unwrap_or_else(default_pinyin_correction_apply)
}

/// 读取持久化的拼音纠正指令应用开关；未设置或类型不符时回落 `true`
pub fn load_pinyin_correction_apply_directive(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE)
        .and_then(|value| value.as_bool())
        .unwrap_or_else(default_pinyin_correction_apply)
}

/// 读取持久化的服务模式；未设置、类型不符或无法识别时回落内部服务
///
/// 服务启动热路径走此单键读取，不拉全量 `load_config`
pub fn load_service_mode(app: &tauri::AppHandle) -> ServiceMode {
    parse_service_mode(read_key(app, KEY_SERVICE_MODE).as_ref())
}

/// 读取持久化的选中识别模型 id；未设置或类型不符时回落空串（未指定）
pub fn load_service_selected_model(app: &tauri::AppHandle) -> String {
    parse_trimmed_string(read_key(app, KEY_SERVICE_SELECTED_MODEL).as_ref())
}

/// 读取持久化的选中录音设备 id；未设置或类型不符时回落空串（未指定）
pub fn load_service_selected_device(app: &tauri::AppHandle) -> String {
    parse_trimmed_string(read_key(app, KEY_SERVICE_SELECTED_DEVICE).as_ref())
}

/// 读取持久化的外部服务程序路径；未设置或类型不符时回落空串（未指定）
pub fn load_service_server_path(app: &tauri::AppHandle) -> String {
    parse_service_server_path(read_key(app, KEY_SERVICE_SERVER_PATH).as_ref())
}

/// 读取持久化的外部服务端口；未设置、类型不符或非法时回落默认端口
pub fn load_service_port(app: &tauri::AppHandle) -> u16 {
    parse_service_port(read_key(app, KEY_SERVICE_PORT).as_ref())
}

/// 读取持久化的外部服务线程数；未设置或类型不符时回落 `0`（自动）
pub fn load_service_threads(app: &tauri::AppHandle) -> u32 {
    parse_service_threads(read_key(app, KEY_SERVICE_THREADS).as_ref())
}

/// 读取持久化的外部服务推理后端；未设置、类型不符或无法识别时回落 CPU
pub fn load_service_provider(app: &tauri::AppHandle) -> ServiceProvider {
    parse_service_provider(read_key(app, KEY_SERVICE_PROVIDER).as_ref())
}

/// 读取持久化的配置结构版本；未设置或类型不符时回落 `0`
pub(super) fn load_schema_version(app: &tauri::AppHandle) -> u32 {
    parse_schema_version(read_key(app, KEY_SCHEMA_VERSION).as_ref())
}

/// 配置写互斥：`update` 的读-改-写非原子，`tauri::command` 可并发执行，
///
/// 无锁时两路更新交错即后写覆盖先写（`lost update`），此处以进程内锁串行化。
/// 加锁点收敛在 `update` / `save_locale` / `migrate` 三个入口，内部函数
/// （`apply_patch` / `migrate_inner` / `persist_diff`）一律不加锁，
/// 避免重复加锁自死锁——新增写入路径必须走这三个入口之一。
pub(super) fn config_write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// 取写锁；锁毒化时记日志后继续（`store.save()` 是原子写盘，半写风险低）
pub(super) fn lock_config() -> std::sync::MutexGuard<'static, ()> {
    config_write_lock().lock().unwrap_or_else(|poison| {
        log::error!("config write lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 逐键写入补丁：只写提交的键 + 版本号，不做整包覆盖。
/// 调用方必须已持 `lock_config` 守卫（当前为 `update` / `save_locale`），本函数不重复加锁。
pub(super) fn apply_patch(app: &tauri::AppHandle, patch: &ConfigPatch) -> anyhow::Result<()> {
    let store = open_config_store(app)?;
    for (key, value) in write_entries(patch) {
        store.set(key, value);
    }
    store.save()?;
    Ok(())
}

/// 补丁对应的待写键值对：**唯一的写入清单**，`apply_patch` 与测试共用
pub(super) fn write_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
    let mut entries = Vec::new();
    if let Some(locale) = patch.locale {
        entries.push((KEY_LOCALE, Value::from(locale.as_str())));
    }
    if let Some(auto_start) = patch.auto_start {
        entries.push((KEY_AUTO_START, Value::from(auto_start)));
    }
    if let Some(remember_window) = patch.remember_window {
        entries.push((KEY_REMEMBER_WINDOW, Value::from(remember_window)));
    }
    if let Some(auto_check_update) = patch.auto_check_update {
        entries.push((KEY_AUTO_CHECK_UPDATE, Value::from(auto_check_update)));
    }
    entries.extend(write_tray_entries(patch));
    if let Some(close_behavior) = patch.close_behavior {
        entries.push((KEY_CLOSE_BEHAVIOR, Value::from(close_behavior.as_str())));
    }
    if let Some(shortcut_quick_open) = patch.shortcut_quick_open.as_deref() {
        entries.push((
            KEY_SHORTCUT_QUICK_OPEN,
            Value::from(shortcut_quick_open.trim()),
        ));
    }
    if let Some(shortcut_output) = patch.shortcut_output {
        entries.push((KEY_SHORTCUT_OUTPUT, Value::from(shortcut_output.as_str())));
    }
    if let Some(shortcut_voice) = patch.shortcut_voice.as_deref() {
        entries.push((KEY_SHORTCUT_VOICE, Value::from(shortcut_voice.trim())));
    }
    if let Some(shortcut_quick_lexicon) = patch.shortcut_quick_lexicon.as_deref() {
        entries.push((
            KEY_SHORTCUT_QUICK_LEXICON,
            Value::from(shortcut_quick_lexicon.trim()),
        ));
    }
    if let Some(shortcut_directive) = patch.shortcut_directive.as_deref() {
        entries.push((
            KEY_SHORTCUT_DIRECTIVE,
            Value::from(shortcut_directive.trim()),
        ));
    }
    entries.extend(write_quick_lexicon_entries(patch));
    if let Some(shortcut_paste_restore) = patch.shortcut_paste_restore {
        entries.push((
            KEY_SHORTCUT_PASTE_RESTORE,
            Value::from(shortcut_paste_restore),
        ));
    }
    if let Some(shortcut_paste_shortcut) = patch.shortcut_paste_shortcut {
        entries.push((
            KEY_SHORTCUT_PASTE_SHORTCUT,
            Value::from(shortcut_paste_shortcut.as_str()),
        ));
    }
    if let Some(custom_model_dirs) = patch.custom_model_dirs.as_ref() {
        entries.push((
            KEY_CUSTOM_MODEL_DIRS,
            Value::from(
                custom_model_dirs
                    .iter()
                    .map(|(key, path)| (key.clone(), Value::from(path.as_str())))
                    .collect::<Map<String, Value>>(),
            ),
        ));
    }
    if let Some(active_lexicon_groups) = patch.active_lexicon_groups.as_ref() {
        entries.push((
            KEY_ACTIVE_LEXICON_GROUPS,
            Value::from(
                active_lexicon_groups
                    .iter()
                    .map(|id| Value::from(id.trim()))
                    .collect::<Vec<Value>>(),
            ),
        ));
    }
    if let Some(strip_trailing_punct) = patch.strip_trailing_punct.as_deref() {
        entries.push((
            KEY_STRIP_TRAILING_PUNCT,
            Value::from(normalize_punct_set(strip_trailing_punct)),
        ));
    }
    entries.extend(write_pinyin_correction_entries(patch));
    entries.extend(write_asr_service_entries(patch));
    entries.push((KEY_SCHEMA_VERSION, Value::from(CURRENT_SCHEMA_VERSION)));
    entries
}

/// 快捷词库（目标分组/收录提醒）补丁对应的待写键值对：`write_entries` 的子清单，保持主清单在行数门禁内
pub(super) fn write_quick_lexicon_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
    let mut entries = Vec::new();
    if let Some(quick_lexicon_group) = patch.quick_lexicon_group.as_deref() {
        let group = quick_lexicon_group.trim();
        entries.push((
            KEY_QUICK_LEXICON_GROUP,
            Value::from(if group.is_empty() {
                default_quick_lexicon_group()
            } else {
                group.to_owned()
            }),
        ));
    }
    if let Some(show_quick_lexicon_notice) = patch.show_quick_lexicon_notice {
        entries.push((
            KEY_SHOW_QUICK_LEXICON_NOTICE,
            Value::from(show_quick_lexicon_notice),
        ));
    }
    if let Some(duration_ms) = patch.quick_lexicon_notice_duration_ms {
        entries.push((
            KEY_QUICK_LEXICON_NOTICE_DURATION_MS,
            Value::from(normalize_quick_lexicon_notice_ms(duration_ms)),
        ));
    }
    if let Some(show_directive_notice) = patch.show_directive_notice {
        entries.push((
            KEY_SHOW_DIRECTIVE_NOTICE,
            Value::from(show_directive_notice),
        ));
    }
    entries
}

/// 托盘与录制指示（开关/位置/间距/样式）补丁对应的待写键值对：`write_entries` 的子清单，保持主清单在行数门禁内
pub(super) fn write_tray_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
    let mut entries = Vec::new();
    if let Some(tray_enabled) = patch.tray_enabled {
        entries.push((KEY_TRAY_ENABLED, Value::from(tray_enabled)));
    }
    if let Some(show_recording_indicator) = patch.show_recording_indicator {
        entries.push((
            KEY_SHOW_RECORDING_INDICATOR,
            Value::from(show_recording_indicator),
        ));
    }
    if let Some(indicator_position) = patch.indicator_position {
        entries.push((
            KEY_INDICATOR_POSITION,
            Value::from(indicator_position.as_str()),
        ));
    }
    if let Some(indicator_margin) = patch.indicator_margin {
        entries.push((
            KEY_INDICATOR_MARGIN,
            Value::from(clamp_indicator_margin(indicator_margin)),
        ));
    }
    if let Some(indicator_accent) = patch.indicator_accent {
        entries.push((KEY_INDICATOR_ACCENT, Value::from(indicator_accent.as_str())));
    }
    if let Some(indicator_opacity) = patch.indicator_opacity {
        entries.push((
            KEY_INDICATOR_OPACITY,
            Value::from(clamp_indicator_opacity(indicator_opacity)),
        ));
    }
    if let Some(indicator_shape) = patch.indicator_shape {
        entries.push((KEY_INDICATOR_SHAPE, Value::from(indicator_shape.as_str())));
    }
    if let Some(indicator_theme) = patch.indicator_theme {
        entries.push((KEY_INDICATOR_THEME, Value::from(indicator_theme.as_str())));
    }
    if let Some(indicator_border) = patch.indicator_border {
        entries.push((KEY_INDICATOR_BORDER, Value::from(indicator_border)));
    }
    entries
}

/// 服务（含识别语言）补丁对应的待写键值对：`write_entries` 的子清单，保持主清单在行数门禁内
pub(super) fn write_asr_service_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
    let mut entries = Vec::new();
    if let Some(asr_language) = patch.asr_language {
        entries.push((KEY_ASR_LANGUAGE, Value::from(asr_language.as_str())));
    }
    if let Some(number_conversion) = patch.number_conversion {
        entries.push((
            KEY_NUMBER_CONVERSION,
            Value::from(number_conversion.as_str()),
        ));
    }
    if let Some(service_mode) = patch.service_mode {
        entries.push((KEY_SERVICE_MODE, Value::from(service_mode.as_str())));
    }
    if let Some(service_selected_model) = patch.service_selected_model.as_deref() {
        entries.push((
            KEY_SERVICE_SELECTED_MODEL,
            Value::from(service_selected_model.trim()),
        ));
    }
    if let Some(service_selected_device) = patch.service_selected_device.as_deref() {
        entries.push((
            KEY_SERVICE_SELECTED_DEVICE,
            Value::from(service_selected_device.trim()),
        ));
    }
    if let Some(service_server_path) = patch.service_server_path.as_deref() {
        entries.push((
            KEY_SERVICE_SERVER_PATH,
            Value::from(service_server_path.trim()),
        ));
    }
    if let Some(service_port) = patch.service_port {
        entries.push((KEY_SERVICE_PORT, Value::from(service_port)));
    }
    if let Some(service_threads) = patch.service_threads {
        entries.push((KEY_SERVICE_THREADS, Value::from(service_threads)));
    }
    if let Some(service_provider) = patch.service_provider {
        entries.push((KEY_SERVICE_PROVIDER, Value::from(service_provider.as_str())));
    }
    entries
}

/// 拼音纠正补丁对应的待写键值对：`write_entries` 的子清单，保持主清单在行数门禁内
pub(super) fn write_pinyin_correction_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
    let mut entries = Vec::new();
    if let Some(pinyin_correction_enabled) = patch.pinyin_correction_enabled {
        entries.push((
            KEY_PINYIN_CORRECTION_ENABLED,
            Value::from(pinyin_correction_enabled),
        ));
    }
    if let Some(pinyin_correction_rules) = patch.pinyin_correction_rules.as_ref() {
        entries.push((
            KEY_PINYIN_CORRECTION_RULES,
            Value::from(
                crate::cores::pinyin_correction::sanitize_rules(pinyin_correction_rules.clone())
                    .iter()
                    .map(|id| Value::from(id.trim()))
                    .collect::<Vec<Value>>(),
            ),
        ));
    }
    if let Some(pinyin_correction_apply_recognition) = patch.pinyin_correction_apply_recognition {
        entries.push((
            KEY_PINYIN_CORRECTION_APPLY_RECOGNITION,
            Value::from(pinyin_correction_apply_recognition),
        ));
    }
    if let Some(pinyin_correction_apply_directive) = patch.pinyin_correction_apply_directive {
        entries.push((
            KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE,
            Value::from(pinyin_correction_apply_directive),
        ));
    }
    entries
}

/// 按外部分类顺序输出 JSON 对象的序列化适配器，绕开 `serde_json::Map` 的键排序
pub(super) struct OrderedConfig<'a> {
    entries: Vec<(&'a str, &'a Value)>,
}

impl Serialize for OrderedConfig<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for (key, value) in &self.entries {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

/// `config.json` 专用序列化器：已知键按 `CONFIG_KEY_ORDER` 分类排序，未知键按字母序追加
pub(super) fn serialize_config(
    cache: &HashMap<String, Value>,
) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
    let mut entries: Vec<(&str, &Value)> = Vec::with_capacity(cache.len());
    for key in CONFIG_KEY_ORDER {
        if let Some(value) = cache.get(*key) {
            entries.push((*key, value));
        }
    }
    let mut extras: Vec<(&str, &Value)> = cache
        .iter()
        .filter(|(key, _)| !CONFIG_KEY_ORDER.contains(&key.as_str()))
        .map(|(key, value)| (key.as_str(), value))
        .collect();
    extras.sort_by(|left, right| left.0.cmp(right.0));
    entries.extend(extras);
    serde_json::to_vec_pretty(&OrderedConfig { entries }).map_err(Into::into)
}

/// 打开配置 store：首次创建时挂上配置专用序列化器，后续复用同一实例
pub(super) fn open_config_store(app: &tauri::AppHandle) -> anyhow::Result<Arc<Store<tauri::Wry>>> {
    app.store_builder(STORE_FILE)
        .serialize(serialize_config)
        .build()
        .context(format!("failed to open {STORE_FILE}"))
}

/// 读取某个键的原始值；打开配置文件失败时记日志并返回 `None`（读路径一律不阻断）。
///
/// 注意：`update` / `setup` 的决策路径不依赖此回落——`update` 在存储不可用时直接失败，
/// `setup` 在存储不可用时跳过自启 enforcement，避免基于全默认快照误决策。
pub(super) fn read_key(app: &tauri::AppHandle, key: &str) -> Option<Value> {
    let store = match open_config_store(app) {
        Ok(store) => store,
        Err(err) => {
            log::warn!("failed to open {STORE_FILE}: {err:#}");
            return None;
        }
    };
    store.get(key)
}

/// 只写回迁移改动过的键、删除被移除的键，未触碰的未知键保持原样
pub(super) fn persist_diff<R: Runtime>(
    store: &Store<R>,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> anyhow::Result<()> {
    let mut changed = false;
    for (key, value) in after {
        if before.get(key) != Some(value) {
            store.set(key.clone(), value.clone());
            changed = true;
        }
    }
    for key in before.keys() {
        if !after.contains_key(key) {
            store.delete(key);
            changed = true;
        }
    }
    if changed {
        store.save()?;
    }
    Ok(())
}

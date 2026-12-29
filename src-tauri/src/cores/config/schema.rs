//! 配置字段的容错反序列化与标签解析辅助。

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::types::{
    AsrLanguage, CloseBehavior, INDICATOR_MARGIN_MAX, INDICATOR_MARGIN_MIN, INDICATOR_OPACITY_MAX,
    INDICATOR_OPACITY_MIN, IndicatorAccent, IndicatorPosition, IndicatorShape, IndicatorTheme,
    NumberConversion, PasteShortcut, ServiceMode, ServiceProvider, ShortcutOutput,
    default_indicator_border, default_indicator_margin, default_indicator_opacity,
    default_pinyin_correction_apply, default_quick_lexicon_group,
    default_quick_lexicon_notice_duration_ms, default_service_port, default_show_directive_notice,
    default_show_quick_lexicon_notice, default_show_recording_indicator, default_tray_enabled,
    normalize_quick_lexicon_notice_ms,
};
use crate::cores::locale::Locale;

/// 容错解析指令执行提醒开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
pub(super) fn de_show_directive_notice<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or(default_show_directive_notice()))
}

/// 容错解析快捷词库收录提醒时长：经 `serde_json::Value` 中转，非数字或越界数据归一化到合法档位
pub(super) fn de_quick_lexicon_notice_duration_ms<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_quick_lexicon_notice_duration_ms(Some(&value)))
}

/// 收录提醒时长的唯一解析口径：缺键/非无符号整数回落默认，其余归一化
pub(super) fn parse_quick_lexicon_notice_duration_ms(value: Option<&Value>) -> u16 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u16::try_from(raw).ok())
        .map_or_else(
            default_quick_lexicon_notice_duration_ms,
            normalize_quick_lexicon_notice_ms,
        )
}

/// 容错解析界面语言：经 `serde_json::Value` 中转，非字符串或未知标签一律回落默认值
pub(super) fn de_locale<'de, D>(deserializer: D) -> Result<Locale, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map_or_default(Locale::parse))
}

/// 容错解析识别语言：经 `serde_json::Value` 中转，非字符串或未知标签一律回落默认值（中文）
pub(super) fn de_asr_language<'de, D>(deserializer: D) -> Result<AsrLanguage, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_asr_language(Some(&value)))
}

/// 识别语言标签的唯一转换口径：缺失、非字符串或未知标签一律回落默认（中文）
pub(super) fn parse_asr_language(value: Option<&Value>) -> AsrLanguage {
    value
        .and_then(Value::as_str)
        .map_or_else(AsrLanguage::default, AsrLanguage::parse)
}

/// 容错解析服务模式：经 `serde_json::Value` 中转，非字符串或未知标签一律回落内部服务
pub(super) fn de_service_mode<'de, D>(deserializer: D) -> Result<ServiceMode, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_mode(Some(&value)))
}

/// 服务模式标签的唯一转换口径：缺失、非字符串或未知标签一律回落内部服务
pub(super) fn parse_service_mode(value: Option<&Value>) -> ServiceMode {
    value
        .and_then(Value::as_str)
        .map_or_else(ServiceMode::default, ServiceMode::parse)
}

/// 容错解析选中识别模型 id：经 `serde_json::Value` 中转，非字符串一律回落空串
pub(super) fn de_service_selected_model<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_trimmed_string(Some(&value)))
}

/// 容错解析选中录音设备 id：经 `serde_json::Value` 中转，非字符串一律回落空串
pub(super) fn de_service_selected_device<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_trimmed_string(Some(&value)))
}

/// 可选字符串配置的唯一转换口径：缺失或非字符串回落空串，其余 trim 后保留
pub(super) fn parse_trimmed_string(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .map_or_default(|raw| raw.trim().to_owned())
}

/// 容错解析外部服务程序路径：经 `serde_json::Value` 中转，非字符串一律回落空串
pub(super) fn de_service_server_path<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_server_path(Some(&value)))
}

/// 服务程序路径的唯一转换口径：缺失或非字符串回落空串，其余 trim 后原样保留
pub(super) fn parse_service_server_path(value: Option<&Value>) -> String {
    parse_trimmed_string(value)
}

/// 容错解析外部服务端口：经 `serde_json::Value` 中转，非 `u16` 或 `0` 一律回落默认端口
pub(super) fn de_service_port<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_port(Some(&value)))
}

/// 服务端口的唯一转换口径：缺失、非数字、超 `u16` 范围或 `0` 一律回落默认端口
pub(super) fn parse_service_port(value: Option<&Value>) -> u16 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u16::try_from(raw).ok())
        .filter(|port| *port != 0)
        .unwrap_or_else(default_service_port)
}

/// 容错解析外部服务线程数：经 `serde_json::Value` 中转，非数字一律回落 `0`（自动）
pub(super) fn de_service_threads<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_threads(Some(&value)))
}

/// 服务线程数的唯一转换口径：缺失、非数字或超 `u32` 范围一律回落 `0`（自动）
pub(super) fn parse_service_threads(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u32::try_from(raw).ok())
        .unwrap_or_default()
}

/// 容错解析外部服务推理后端：经 `serde_json::Value` 中转，非字符串或未知标签一律回落 CPU
pub(super) fn de_service_provider<'de, D>(deserializer: D) -> Result<ServiceProvider, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_provider(Some(&value)))
}

/// 推理后端标签的唯一转换口径：缺失、非字符串或未知标签一律回落 CPU
pub(super) fn parse_service_provider(value: Option<&Value>) -> ServiceProvider {
    value
        .and_then(Value::as_str)
        .map_or_else(ServiceProvider::default, ServiceProvider::parse)
}

/// 容错解析开机自启：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`false`）
pub(super) fn de_auto_start<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析记住窗口状态：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`false`）
pub(super) fn de_remember_window<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析自动检查更新：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`false`）
pub(super) fn de_auto_check_update<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析系统托盘开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
pub(super) fn de_tray_enabled<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or(default_tray_enabled()))
}

/// 容错解析录制/识别悬浮指示开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
pub(super) fn de_show_recording_indicator<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_bool()
        .unwrap_or(default_show_recording_indicator()))
}

/// 容错解析快捷词库收录提醒开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
pub(super) fn de_show_quick_lexicon_notice<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_bool()
        .unwrap_or(default_show_quick_lexicon_notice()))
}

/// 容错解析悬浮指示位置：经 `serde_json::Value` 中转，非字符串或未知标签回落下方
pub(super) fn de_indicator_position<'de, D>(deserializer: D) -> Result<IndicatorPosition, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_position(Some(&value)))
}

/// 悬浮指示位置的唯一转换口径：缺失、非字符串或未知标签回落下方
pub(super) fn parse_indicator_position(value: Option<&Value>) -> IndicatorPosition {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorPosition::default, IndicatorPosition::parse)
}

/// 容错解析悬浮指示间距：经 `serde_json::Value` 中转，数值夹紧到合法范围，其余回落默认
pub(super) fn de_indicator_margin<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_margin(Some(&value)))
}

/// 悬浮指示间距的唯一转换口径：缺键/非数字回落默认；数值夹紧到 0..=256
pub(super) fn parse_indicator_margin(value: Option<&Value>) -> u16 {
    let Some(raw) = value.and_then(Value::as_u64) else {
        return default_indicator_margin();
    };
    let clamped = raw.clamp(
        u64::from(INDICATOR_MARGIN_MIN),
        u64::from(INDICATOR_MARGIN_MAX),
    );
    u16::try_from(clamped).unwrap_or_else(|_| default_indicator_margin())
}

/// 容错解析悬浮指示强调色：经 `serde_json::Value` 中转，非字符串或未知标签回落信号红
pub(super) fn de_indicator_accent<'de, D>(deserializer: D) -> Result<IndicatorAccent, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_accent(Some(&value)))
}

/// 悬浮指示强调色的唯一转换口径：缺失、非字符串或未知标签回落信号红
pub(super) fn parse_indicator_accent(value: Option<&Value>) -> IndicatorAccent {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorAccent::default, IndicatorAccent::parse)
}

/// 容错解析悬浮指示背景不透明度：经 `serde_json::Value` 中转，数值夹紧到 25..=100，其余回落默认
pub(super) fn de_indicator_opacity<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_opacity(Some(&value)))
}

/// 悬浮指示背景不透明度的唯一转换口径：缺键/非数字回落默认；数值夹紧到 25..=100
pub(super) fn parse_indicator_opacity(value: Option<&Value>) -> u8 {
    let Some(raw) = value.and_then(Value::as_u64) else {
        return default_indicator_opacity();
    };
    let clamped = raw.clamp(
        u64::from(INDICATOR_OPACITY_MIN),
        u64::from(INDICATOR_OPACITY_MAX),
    );
    u8::try_from(clamped).unwrap_or_else(|_| default_indicator_opacity())
}

/// 容错解析悬浮指示圆角形态：经 `serde_json::Value` 中转，非字符串或未知标签回落胶囊
pub(super) fn de_indicator_shape<'de, D>(deserializer: D) -> Result<IndicatorShape, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_shape(Some(&value)))
}

/// 悬浮指示圆角形态的唯一转换口径：缺失、非字符串或未知标签回落胶囊
pub(super) fn parse_indicator_shape(value: Option<&Value>) -> IndicatorShape {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorShape::default, IndicatorShape::parse)
}

/// 容错解析悬浮指示主题：经 `serde_json::Value` 中转，非字符串或未知标签回落深色
pub(super) fn de_indicator_theme<'de, D>(deserializer: D) -> Result<IndicatorTheme, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_theme(Some(&value)))
}

/// 悬浮指示主题的唯一转换口径：缺失、非字符串或未知标签回落深色
pub(super) fn parse_indicator_theme(value: Option<&Value>) -> IndicatorTheme {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorTheme::default, IndicatorTheme::parse)
}

/// 容错解析悬浮指示描边开关：经 `serde_json::Value` 中转，非布尔值回落开启（`true`）
pub(super) fn de_indicator_border<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or(default_indicator_border()))
}

/// 容错解析关闭窗口行为：经 `serde_json::Value` 中转，非字符串或未知标签一律回落默认值
pub(super) fn de_close_behavior<'de, D>(deserializer: D) -> Result<CloseBehavior, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map_or_default(CloseBehavior::parse))
}

/// 容错解析快速打开快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
pub(super) fn de_shortcut_quick_open<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析语音识别快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
pub(super) fn de_shortcut_voice<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析快捷词库快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
pub(super) fn de_shortcut_quick_lexicon<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析指令快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
pub(super) fn de_shortcut_directive<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析快捷词库目标分组：空白与非字符串一律回落全局分组
pub(super) fn de_quick_lexicon_group<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .map(str::trim)
        .filter(|group| !group.is_empty())
        .map_or_else(default_quick_lexicon_group, str::to_owned))
}

/// 容错解析输出方式：未知标签与非字符串一律回落剪贴板；缺键走字段默认值
pub(super) fn de_shortcut_output<'de, D>(deserializer: D) -> Result<ShortcutOutput, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .map_or(ShortcutOutput::Clipboard, ShortcutOutput::parse))
}

/// 容错解析粘贴恢复开关：经 `serde_json::Value` 中转，非布尔值一律回落 `false`（保持覆盖）
pub(super) fn de_shortcut_paste_restore<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析粘贴组合：未知标签与非字符串一律回落默认；缺键走字段默认值
pub(super) fn de_shortcut_paste_shortcut<'de, D>(deserializer: D) -> Result<PasteShortcut, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .map_or_else(PasteShortcut::default, PasteShortcut::parse))
}

/// 容错解析句末移除标点集：经 `serde_json::Value` 中转，非字符串一律回落空串（不处理）
pub(super) fn de_strip_trailing_punct<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map_or_default(str::to_owned))
}

/// 容错解析数字转换：经 `serde_json::Value` 中转，非字符串或未知标签一律回落不转换
pub(super) fn de_number_conversion<'de, D>(deserializer: D) -> Result<NumberConversion, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .map_or_else(NumberConversion::default, NumberConversion::parse))
}

/// 标点集归一化：去空白、去重（保首次序）；写入侧唯一口径，纯函数可单测
pub(super) fn normalize_punct_set(raw: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    raw.chars()
        .filter(|c| !c.is_whitespace())
        .filter(|c| seen.insert(*c))
        .collect()
}

/// 容错解析拼音纠正总开关：经 `serde_json::Value` 中转，非布尔值一律回落 `false`（关闭）
pub(super) fn de_pinyin_correction_enabled<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析拼音纠正选中规则：经 `serde_json::Value` 中转，非数组一律回落空数组；
/// 逐项只保留 trim 后非空的已知规则 id（保首次序去重）
pub(super) fn de_pinyin_correction_rules<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_pinyin_correction_rules(Some(&value)))
}

/// 选中规则 id 列表的唯一转换口径：缺失、非数组一律回落空数组
pub(super) fn parse_pinyin_correction_rules(value: Option<&Value>) -> Vec<String> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let raw: Vec<String> = list
        .iter()
        .filter_map(|item| {
            item.as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        })
        .collect();
    crate::cores::pinyin_correction::sanitize_rules(raw)
}

/// 容错解析拼音纠正应用范围开关：经 `serde_json::Value` 中转，非布尔值一律回落 `true`
pub(super) fn de_pinyin_correction_apply<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_bool()
        .unwrap_or_else(default_pinyin_correction_apply))
}

/// 容错解析用户指定模型目录：经 `serde_json::Value` 中转，非对象一律回落空映射；
/// 键值非字符串（或空串）的条目逐项丢弃，只保留 `{模型 id: 非空绝对路径}`
pub(super) fn de_custom_model_dirs<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_custom_model_dirs(Some(&value)))
}

/// 用户指定目录映射的唯一转换口径：缺失、非对象一律回落空映射；
/// 逐项只保留 trim 后非空的值，路径是否绝对由写入入口校验
pub(super) fn parse_custom_model_dirs(value: Option<&Value>) -> HashMap<String, String> {
    let Some(map) = value.and_then(Value::as_object) else {
        return HashMap::new();
    };
    map.iter()
        .filter_map(|(key, raw)| {
            raw.as_str()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(|path| (key.clone(), path.to_owned()))
        })
        .collect()
}

/// 容错解析词库生效分组：经 `serde_json::Value` 中转，非数组一律回落空数组；
/// 逐项只保留 trim 后非空的字符串
pub(super) fn de_active_lexicon_groups<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_active_lexicon_groups(Some(&value)))
}

/// 生效分组 id 列表的唯一转换口径：缺失、非数组一律回落空数组（仅全局组生效）
pub(super) fn parse_active_lexicon_groups(value: Option<&Value>) -> Vec<String> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|raw| {
            raw.as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

/// 容错解析结构版本：经 `parse_schema_version` 统一处理脏值
pub(super) fn de_schema_version<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_schema_version(Some(&value)))
}

/// 版本键原始值到 `u32` 的唯一转换口径：缺失、非无符号整数、超 `u32` 范围一律回落 `0`
pub(super) fn parse_schema_version(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u32::try_from(raw).ok())
        .unwrap_or_default()
}

//! 配置结构与局部更新补丁。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::super::schema::{
    de_active_lexicon_groups, de_asr_language, de_auto_check_update, de_auto_start,
    de_close_behavior, de_custom_model_dirs, de_indicator_accent, de_indicator_border,
    de_indicator_margin, de_indicator_opacity, de_indicator_position, de_indicator_shape,
    de_indicator_theme, de_locale, de_number_conversion, de_pinyin_correction_apply,
    de_pinyin_correction_enabled, de_pinyin_correction_rules, de_quick_lexicon_group,
    de_quick_lexicon_notice_duration_ms, de_remember_window, de_schema_version, de_service_mode,
    de_service_port, de_service_provider, de_service_selected_device, de_service_selected_model,
    de_service_server_path, de_service_threads, de_shortcut_directive, de_shortcut_output,
    de_shortcut_paste_restore, de_shortcut_paste_shortcut, de_shortcut_quick_lexicon,
    de_shortcut_quick_open, de_shortcut_voice, de_show_directive_notice,
    de_show_quick_lexicon_notice, de_show_recording_indicator, de_strip_trailing_punct,
    de_tray_enabled,
};
use super::defaults::{
    default_indicator_accent, default_indicator_border, default_indicator_margin,
    default_indicator_opacity, default_indicator_position, default_indicator_shape,
    default_indicator_theme, default_pinyin_correction_apply, default_quick_lexicon_group,
    default_quick_lexicon_notice_duration_ms, default_service_port, default_show_directive_notice,
    default_show_quick_lexicon_notice, default_show_recording_indicator, default_tray_enabled,
};
use super::enums::{
    AsrLanguage, CloseBehavior, IndicatorAccent, IndicatorPosition, IndicatorShape, IndicatorTheme,
    NumberConversion, PasteShortcut, ServiceMode, ServiceProvider, ShortcutOutput,
};
use crate::cores::locale::Locale;

/// 应用完整配置：各持久化项聚合于此，`store` 内仍按扁平键（`KEY_*`）逐项存储。
/// 新增字段必须能 `Default`（否则旧文件缺键会解析失败）；写路径统一走 `apply_patch` 逐键写入，
/// 禁止用陈旧的 `Config` 整体覆盖。
///
/// 新增一个配置项的固定步骤：
/// `KEY_*` 常量 → 本结构体加字段 → `ConfigPatch` 加同名 `Option` 字段 → `load_config` 回填
/// → 需要运行时副作用则加进 `apply_runtime_effects` → `reset_patch` 补默认值
/// → 需跨键规整（如托盘关闭时禁最小化）则加进 `coerce_patch` → `cargo test` 重生成绑定。
///
/// `CURRENT_SCHEMA_VERSION` 与应用大版本对齐：仅大版本发布时递增，并在 `MIGRATIONS`
/// 末尾补一级迁移；同一大版本内调整配置结构不递增 schema。
/// 布尔开关天然扁平并存（与 `store` 扁平键一一对应），不为 lint 拆结构。
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct Config {
    /// 配置结构版本：旧文件缺键时回落 `0`，任何写入都会带上当前版本号
    #[serde(deserialize_with = "de_schema_version")]
    #[specta(type = u32)]
    pub schema_version: u32,
    /// 界面语言：缺失、类型不符或无法识别时回落默认值，绝不让整包解析失败
    #[serde(deserialize_with = "de_locale")]
    #[specta(type = Locale)]
    pub locale: Locale,
    /// 开机自启：缺失或类型不符时回落 `false`，绝不让整包解析失败
    #[serde(deserialize_with = "de_auto_start")]
    #[specta(type = bool)]
    pub auto_start: bool,
    /// 记住窗口状态：缺失或类型不符时回落 `false`，绝不让整包解析失败
    #[serde(deserialize_with = "de_remember_window")]
    #[specta(type = bool)]
    pub remember_window: bool,
    /// 自动检查更新：缺失或类型不符时回落 `false`，绝不让整包解析失败
    #[serde(deserialize_with = "de_auto_check_update")]
    #[specta(type = bool)]
    pub auto_check_update: bool,
    /// 系统托盘开关：缺失或类型不符时回落默认值（`true`），绝不让整包解析失败
    #[serde(default = "default_tray_enabled", deserialize_with = "de_tray_enabled")]
    #[specta(type = bool)]
    pub tray_enabled: bool,
    /// 录制/识别悬浮指示开关：缺失或类型不符时回落默认值（`true`），绝不让整包解析失败
    #[serde(
        default = "default_show_recording_indicator",
        deserialize_with = "de_show_recording_indicator"
    )]
    #[specta(type = bool)]
    pub show_recording_indicator: bool,
    /// 悬浮指示位置：上方/下方，缺失或无法识别回落下方
    #[serde(
        default = "default_indicator_position",
        deserialize_with = "de_indicator_position"
    )]
    #[specta(type = IndicatorPosition)]
    pub indicator_position: IndicatorPosition,
    /// 悬浮指示间距（逻辑像素，0..=256）：缺失、类型不符回落默认，越界数值夹紧到范围
    #[serde(
        default = "default_indicator_margin",
        deserialize_with = "de_indicator_margin"
    )]
    #[specta(type = u16)]
    pub indicator_margin: u16,
    /// 悬浮指示强调色：缺失、类型不符或未知标签回落信号红
    #[serde(
        default = "default_indicator_accent",
        deserialize_with = "de_indicator_accent"
    )]
    #[specta(type = IndicatorAccent)]
    pub indicator_accent: IndicatorAccent,
    /// 悬浮指示背景不透明度（百分比，25..=100）：缺失、类型不符回落默认，越界数值夹紧
    #[serde(
        default = "default_indicator_opacity",
        deserialize_with = "de_indicator_opacity"
    )]
    #[specta(type = u8)]
    pub indicator_opacity: u8,
    /// 悬浮指示圆角形态：缺失、类型不符或未知标签回落胶囊
    #[serde(
        default = "default_indicator_shape",
        deserialize_with = "de_indicator_shape"
    )]
    #[specta(type = IndicatorShape)]
    pub indicator_shape: IndicatorShape,
    /// 悬浮指示主题：缺失、类型不符或未知标签回落深色
    #[serde(
        default = "default_indicator_theme",
        deserialize_with = "de_indicator_theme"
    )]
    #[specta(type = IndicatorTheme)]
    pub indicator_theme: IndicatorTheme,
    /// 悬浮指示描边开关：缺失或类型不符回落开启（`true`）
    #[serde(
        default = "default_indicator_border",
        deserialize_with = "de_indicator_border"
    )]
    #[specta(type = bool)]
    pub indicator_border: bool,
    /// 关闭窗口行为：缺失、类型不符或无法识别时回落弹窗提示，绝不让整包解析失败
    #[serde(deserialize_with = "de_close_behavior")]
    #[specta(type = CloseBehavior)]
    pub close_behavior: CloseBehavior,
    /// 快速打开应用的全局快捷键：缺失或类型不符时回落空字符串（禁用），绝不让整包解析失败
    #[serde(deserialize_with = "de_shortcut_quick_open")]
    #[specta(type = String)]
    pub shortcut_quick_open: String,
    /// 语音识别的全局快捷键：缺失或类型不符时回落空字符串（禁用），绝不让整包解析失败
    #[serde(deserialize_with = "de_shortcut_voice")]
    #[specta(type = String)]
    pub shortcut_voice: String,
    /// 快捷词库的全局快捷键：缺失或类型不符时回落空字符串（禁用），仅服务运行时注册
    #[serde(deserialize_with = "de_shortcut_quick_lexicon")]
    #[specta(type = String)]
    pub shortcut_quick_lexicon: String,
    /// 指令触发的全局快捷键：缺失或类型不符时回落空字符串（禁用），仅服务运行时注册
    #[serde(deserialize_with = "de_shortcut_directive")]
    #[specta(type = String)]
    pub shortcut_directive: String,
    /// 快捷词库目标分组 id：缺失、类型不符或空白时回落全局分组
    #[serde(deserialize_with = "de_quick_lexicon_group")]
    #[specta(type = String)]
    pub quick_lexicon_group: String,
    /// 快捷词库收录提醒：缺失或类型不符时回落默认值（`true`）
    #[serde(
        default = "default_show_quick_lexicon_notice",
        deserialize_with = "de_show_quick_lexicon_notice"
    )]
    #[specta(type = bool)]
    pub show_quick_lexicon_notice: bool,
    /// 快捷词库收录提醒时长（毫秒，1–3 秒、步长 0.5 秒）：缺失或类型不符回落默认 2000
    #[serde(
        default = "default_quick_lexicon_notice_duration_ms",
        deserialize_with = "de_quick_lexicon_notice_duration_ms"
    )]
    #[specta(type = u16)]
    pub quick_lexicon_notice_duration_ms: u16,
    /// 指令执行提醒开关：缺失或类型不符时回落默认值（`true`）
    #[serde(
        default = "default_show_directive_notice",
        deserialize_with = "de_show_directive_notice"
    )]
    #[specta(type = bool)]
    pub show_directive_notice: bool,
    /// 快捷键语音识别结果的输出方式：缺失或无法识别时回落写入剪贴板
    #[serde(deserialize_with = "de_shortcut_output")]
    #[specta(type = ShortcutOutput)]
    pub shortcut_output: ShortcutOutput,
    /// 粘贴后是否恢复原剪贴板：缺失或类型不符时回落 `false`（保持覆盖），仅 `paste` 模式生效
    #[serde(deserialize_with = "de_shortcut_paste_restore")]
    #[specta(type = bool)]
    pub shortcut_paste_restore: bool,
    /// 模拟粘贴快捷键组合：缺失或无法识别时回落默认（`Ctrl+V`），仅 `paste` 模式生效
    #[serde(deserialize_with = "de_shortcut_paste_shortcut")]
    #[specta(type = PasteShortcut)]
    pub shortcut_paste_shortcut: PasteShortcut,
    /// 各模型的用户指定目录：`{模型 id: 绝对路径}`，目录名不强制匹配；
    /// 缺失或类型不符时回落空映射（全部走应用管理目录）
    #[serde(deserialize_with = "de_custom_model_dirs")]
    #[specta(type = HashMap<String, String>)]
    pub custom_model_dirs: HashMap<String, String>,
    /// 词库生效分组 id 列表；缺失或脏值回落空数组（仅全局组生效）
    #[serde(deserialize_with = "de_active_lexicon_groups")]
    #[specta(type = Vec<String>)]
    pub active_lexicon_groups: Vec<String>,
    /// 句末移除标点集：识别输出前剥掉一个句末命中标点；缺失或类型不符回落空串（不处理）
    #[serde(deserialize_with = "de_strip_trailing_punct")]
    #[specta(type = String)]
    pub strip_trailing_punct: String,
    /// 数字转换：识别输出前把文本中的数字转为目标形式；缺失、类型不符或无法识别回落不转换
    #[serde(deserialize_with = "de_number_conversion")]
    #[specta(type = NumberConversion)]
    pub number_conversion: NumberConversion,
    /// 拼音纠正总开关：缺失或类型不符时回落 `false`（关闭）
    #[serde(deserialize_with = "de_pinyin_correction_enabled")]
    #[specta(type = bool)]
    pub pinyin_correction_enabled: bool,
    /// 拼音纠正选中规则 id 列表；缺失或脏值回落空数组（全不纠正）
    #[serde(deserialize_with = "de_pinyin_correction_rules")]
    #[specta(type = Vec<String>)]
    pub pinyin_correction_rules: Vec<String>,
    /// 拼音纠正是否应用于识别：缺失或类型不符时回落 `true`
    #[serde(
        default = "default_pinyin_correction_apply",
        deserialize_with = "de_pinyin_correction_apply"
    )]
    #[specta(type = bool)]
    pub pinyin_correction_apply_recognition: bool,
    /// 拼音纠正是否应用于指令：缺失或类型不符时回落 `true`
    #[serde(
        default = "default_pinyin_correction_apply",
        deserialize_with = "de_pinyin_correction_apply"
    )]
    #[specta(type = bool)]
    pub pinyin_correction_apply_directive: bool,
    /// 识别语言：缺失、类型不符或无法识别时回落中文，绝不让整包解析失败
    #[serde(deserialize_with = "de_asr_language")]
    #[specta(type = AsrLanguage)]
    pub asr_language: AsrLanguage,
    /// 服务模式：缺失、类型不符或无法识别时回落内部服务，绝不让整包解析失败
    #[serde(deserialize_with = "de_service_mode")]
    #[specta(type = ServiceMode)]
    pub service_mode: ServiceMode,
    /// 选中识别模型 id：缺失或类型不符时回落空串（未指定）
    #[serde(deserialize_with = "de_service_selected_model")]
    #[specta(type = String)]
    pub service_selected_model: String,
    /// 选中录音设备 id：缺失或类型不符时回落空串（未指定）
    #[serde(deserialize_with = "de_service_selected_device")]
    #[specta(type = String)]
    pub service_selected_device: String,
    /// 外部服务程序路径：缺失或类型不符时回落空串（未指定）
    #[serde(deserialize_with = "de_service_server_path")]
    #[specta(type = String)]
    pub service_server_path: String,
    /// 外部服务端口：缺失、类型不符或非法时回落默认端口
    #[serde(deserialize_with = "de_service_port")]
    #[specta(type = u16)]
    pub service_port: u16,
    /// 外部服务线程数：`0` 表示跟随内部模式（可用核数减一）；缺失或脏值回落 `0`
    #[serde(deserialize_with = "de_service_threads")]
    #[specta(type = u32)]
    pub service_threads: u32,
    /// 外部服务推理后端：缺失、类型不符或无法识别时回落 CPU
    #[serde(deserialize_with = "de_service_provider")]
    #[specta(type = ServiceProvider)]
    pub service_provider: ServiceProvider,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 0,
            locale: Locale::default(),
            auto_start: false,
            remember_window: false,
            auto_check_update: false,
            tray_enabled: default_tray_enabled(),
            show_recording_indicator: default_show_recording_indicator(),
            indicator_position: default_indicator_position(),
            indicator_margin: default_indicator_margin(),
            indicator_accent: default_indicator_accent(),
            indicator_opacity: default_indicator_opacity(),
            indicator_shape: default_indicator_shape(),
            indicator_theme: default_indicator_theme(),
            indicator_border: default_indicator_border(),
            close_behavior: CloseBehavior::default(),
            shortcut_quick_open: String::new(),
            shortcut_voice: String::new(),
            shortcut_quick_lexicon: String::new(),
            shortcut_directive: String::new(),
            quick_lexicon_group: default_quick_lexicon_group(),
            show_quick_lexicon_notice: default_show_quick_lexicon_notice(),
            quick_lexicon_notice_duration_ms: default_quick_lexicon_notice_duration_ms(),
            show_directive_notice: default_show_directive_notice(),
            shortcut_output: ShortcutOutput::default(),
            shortcut_paste_restore: false,
            shortcut_paste_shortcut: PasteShortcut::default(),
            custom_model_dirs: HashMap::new(),
            active_lexicon_groups: Vec::new(),
            strip_trailing_punct: String::new(),
            number_conversion: NumberConversion::default(),
            pinyin_correction_enabled: false,
            pinyin_correction_rules: Vec::new(),
            pinyin_correction_apply_recognition: default_pinyin_correction_apply(),
            pinyin_correction_apply_directive: default_pinyin_correction_apply(),
            asr_language: AsrLanguage::default(),
            service_mode: ServiceMode::default(),
            service_selected_model: String::new(),
            service_selected_device: String::new(),
            service_server_path: String::new(),
            service_port: default_service_port(),
            service_threads: 0,
            service_provider: ServiceProvider::default(),
        }
    }
}

/// 局部更新补丁：字段缺省或为 `null` 均表示"不改该键"，非 `null` 表示写入该值
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct ConfigPatch {
    /// 界面语言
    pub locale: Option<Locale>,
    /// 开机自启
    pub auto_start: Option<bool>,
    /// 记住窗口状态
    pub remember_window: Option<bool>,
    /// 自动检查更新
    pub auto_check_update: Option<bool>,
    /// 系统托盘开关
    pub tray_enabled: Option<bool>,
    /// 录制/识别悬浮指示开关
    pub show_recording_indicator: Option<bool>,
    /// 悬浮指示位置（上方 / 下方）
    pub indicator_position: Option<IndicatorPosition>,
    /// 悬浮指示间距（逻辑像素，写入时夹紧到 0..=256）
    pub indicator_margin: Option<u16>,
    /// 悬浮指示强调色（信号红 / 琥珀 / 天蓝 / 翡翠 / 紫罗兰）
    pub indicator_accent: Option<IndicatorAccent>,
    /// 悬浮指示背景不透明度（百分比，写入时夹紧到 25..=100）
    pub indicator_opacity: Option<u8>,
    /// 悬浮指示圆角形态（胶囊 / 圆角 / 直角）
    pub indicator_shape: Option<IndicatorShape>,
    /// 悬浮指示主题（深色 / 浅色 / 跟随系统）
    pub indicator_theme: Option<IndicatorTheme>,
    /// 悬浮指示描边开关
    pub indicator_border: Option<bool>,
    /// 关闭窗口行为
    pub close_behavior: Option<CloseBehavior>,
    /// 快速打开应用的全局快捷键；空字符串表示禁用
    pub shortcut_quick_open: Option<String>,
    /// 语音识别的全局快捷键；空字符串表示禁用
    pub shortcut_voice: Option<String>,
    /// 快捷词库的全局快捷键；空字符串表示禁用，仅服务运行时注册
    pub shortcut_quick_lexicon: Option<String>,
    /// 指令触发的全局快捷键；空字符串表示禁用，仅服务运行时注册
    pub shortcut_directive: Option<String>,
    /// 快捷词库目标分组 id；空白回落全局分组
    pub quick_lexicon_group: Option<String>,
    /// 快捷词库收录提醒开关
    pub show_quick_lexicon_notice: Option<bool>,
    /// 快捷词库收录提醒时长（毫秒，写入时夹紧并对齐 0.5 秒步长）
    pub quick_lexicon_notice_duration_ms: Option<u16>,
    /// 指令执行提醒开关
    pub show_directive_notice: Option<bool>,
    /// 快捷键语音识别结果的输出方式
    pub shortcut_output: Option<ShortcutOutput>,
    /// 粘贴后是否恢复原剪贴板
    pub shortcut_paste_restore: Option<bool>,
    /// 模拟粘贴快捷键组合
    pub shortcut_paste_shortcut: Option<PasteShortcut>,
    /// 各模型的用户指定目录（整包替换写该键）
    pub custom_model_dirs: Option<HashMap<String, String>>,
    /// 词库生效分组 id 列表
    pub active_lexicon_groups: Option<Vec<String>>,
    /// 句末移除标点集（写入时归一化：去空格去重）
    pub strip_trailing_punct: Option<String>,
    /// 识别文本的数字呈现形式
    pub number_conversion: Option<NumberConversion>,
    /// 拼音纠正总开关
    pub pinyin_correction_enabled: Option<bool>,
    /// 拼音纠正选中规则 id 列表（写入时清洗：去空、只留已知、去重）
    pub pinyin_correction_rules: Option<Vec<String>>,
    /// 拼音纠正是否应用于识别
    pub pinyin_correction_apply_recognition: Option<bool>,
    /// 拼音纠正是否应用于指令
    pub pinyin_correction_apply_directive: Option<bool>,
    /// 识别语言（自动 / 中文）
    pub asr_language: Option<AsrLanguage>,
    /// 服务模式（内部 / 本机外部服务）
    pub service_mode: Option<ServiceMode>,
    /// 选中识别模型 id（空串表示未指定）
    pub service_selected_model: Option<String>,
    /// 选中录音设备 id（空串表示未指定）
    pub service_selected_device: Option<String>,
    /// 外部服务程序路径（空串表示未指定）
    pub service_server_path: Option<String>,
    /// 外部服务端口
    pub service_port: Option<u16>,
    /// 外部服务线程数（`0` 表示自动）
    pub service_threads: Option<u32>,
    /// 外部服务推理后端
    pub service_provider: Option<ServiceProvider>,
}

//! 配置中心：后端 `config.json` 的读写、迁移与运行时副作用（语言/自启/托盘/窗口恢复）。

use anyhow::Context;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use specta::Type;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::Runtime;
use tauri_plugin_store::{Store, StoreExt};

use crate::cores::locale::Locale;

/// 应用配置在 `tauri-plugin-store` 里的文件名（落在系统应用数据目录）
pub const STORE_FILE: &str = "config.json";
/// 配置结构版本在配置文件中的键名
const KEY_SCHEMA_VERSION: &str = "schema_version";
/// 界面语言在配置文件中的键名
const KEY_LOCALE: &str = "locale";
/// 识别语言在配置文件中的键名：`auto` 跟随音频，`chinese` 统一按中文解码
const KEY_ASR_LANGUAGE: &str = "asr_language";
/// 服务模式在配置文件中的键名：`internal` 用应用内嵌识别器，`external` 调外部服务进程
const KEY_SERVICE_MODE: &str = "service_mode";
/// 选中识别模型 id 在配置文件中的键名；空串表示未指定（按首个就绪模型解析）
const KEY_SERVICE_SELECTED_MODEL: &str = "service_selected_model";
/// 选中录音设备 id 在配置文件中的键名；空串表示未指定（按系统默认/首个设备解析）
const KEY_SERVICE_SELECTED_DEVICE: &str = "service_selected_device";
/// 外部服务程序路径在配置文件中的键名；空串表示未指定
const KEY_SERVICE_SERVER_PATH: &str = "service_server_path";
/// 外部服务端口在配置文件中的键名；缺失或非法时回落默认端口
const KEY_SERVICE_PORT: &str = "service_port";
/// 外部服务线程数在配置文件中的键名；`0` 表示跟随内部模式（可用核数减一）
const KEY_SERVICE_THREADS: &str = "service_threads";
/// 外部服务推理后端在配置文件中的键名：`cpu` / `cuda` / `coreml`
const KEY_SERVICE_PROVIDER: &str = "service_provider";
/// 开机自启在配置文件中的键名
const KEY_AUTO_START: &str = "auto_start";
/// 记住窗口状态在配置文件中的键名
const KEY_REMEMBER_WINDOW: &str = "remember_window";
/// 自动检查更新在配置文件中的键名
const KEY_AUTO_CHECK_UPDATE: &str = "auto_check_update";
/// 录制/识别悬浮指示开关在配置文件中的键名；关闭时隐藏悬浮窗、托盘录制态与窗口内兜底
const KEY_SHOW_RECORDING_INDICATOR: &str = "show_recording_indicator";
/// 悬浮指示位置在配置文件中的键名：`top` / `bottom`
const KEY_INDICATOR_POSITION: &str = "indicator_position";
/// 悬浮指示间距（逻辑像素）在配置文件中的键名；范围 0..=256，默认 64
const KEY_INDICATOR_MARGIN: &str = "indicator_margin";
/// 悬浮指示强调色在配置文件中的键名：`signal_red` / `amber` / `sky` / `emerald` / `violet`
const KEY_INDICATOR_ACCENT: &str = "indicator_accent";
/// 悬浮指示背景不透明度（百分比）在配置文件中的键名；范围 25..=100，默认 75
const KEY_INDICATOR_OPACITY: &str = "indicator_opacity";
/// 悬浮指示圆角形态在配置文件中的键名：`pill` / `rounded` / `square`
const KEY_INDICATOR_SHAPE: &str = "indicator_shape";
/// 悬浮指示主题在配置文件中的键名：`dark` / `light` / `system`
const KEY_INDICATOR_THEME: &str = "indicator_theme";
/// 悬浮指示描边开关在配置文件中的键名；默认开启
const KEY_INDICATOR_BORDER: &str = "indicator_border";
/// 系统托盘开关在配置文件中的键名
const KEY_TRAY_ENABLED: &str = "tray_enabled";
/// 关闭窗口行为在配置文件中的键名
const KEY_CLOSE_BEHAVIOR: &str = "close_behavior";
/// 快速打开应用的全局快捷键在配置文件中的键名；空字符串表示禁用
const KEY_SHORTCUT_QUICK_OPEN: &str = "shortcut_quick_open";
/// 语音识别的全局快捷键在配置文件中的键名；空字符串表示禁用
const KEY_SHORTCUT_VOICE: &str = "shortcut_voice";
/// 快捷词库的全局快捷键在配置文件中的键名；空字符串表示禁用，仅服务运行时注册
const KEY_SHORTCUT_QUICK_LEXICON: &str = "shortcut_quick_lexicon";
/// 指令触发的全局快捷键在配置文件中的键名；空字符串表示禁用，仅服务运行时注册
const KEY_SHORTCUT_DIRECTIVE: &str = "shortcut_directive";
/// 快捷词库目标分组在配置文件中的键名；缺失或未知分组回落全局分组
const KEY_QUICK_LEXICON_GROUP: &str = "quick_lexicon_group";
/// 快捷词库收录提醒开关在配置文件中的键名；控制是否通过浮窗显示收录结果
const KEY_SHOW_QUICK_LEXICON_NOTICE: &str = "show_quick_lexicon_notice";
/// 快捷词库收录提醒时长（毫秒）在配置文件中的键名
const KEY_QUICK_LEXICON_NOTICE_DURATION_MS: &str = "quick_lexicon_notice_duration_ms";
/// 指令执行提醒开关在配置文件中的键名；控制指令回放成功后是否通过浮窗显示提醒
const KEY_SHOW_DIRECTIVE_NOTICE: &str = "show_directive_notice";
/// 快捷键语音识别结果的输出方式在配置文件中的键名
const KEY_SHORTCUT_OUTPUT: &str = "shortcut_output";
/// 粘贴后是否恢复原剪贴板在配置文件中的键名；仅 `paste` 模式生效
const KEY_SHORTCUT_PASTE_RESTORE: &str = "shortcut_paste_restore";
/// 模拟粘贴快捷键组合在配置文件中的键名；仅 `paste` 模式生效
const KEY_SHORTCUT_PASTE_SHORTCUT: &str = "shortcut_paste_shortcut";
/// 各模型的用户指定目录在配置文件中的键名；值为 `{模型 id: 绝对路径}`，缺键或脏值回落空映射
const KEY_CUSTOM_MODEL_DIRS: &str = "custom_model_dirs";
/// 词库生效分组在配置文件中的键名；值为分组 id 数组，缺失或脏值回落空数组（仅全局组生效）
const KEY_ACTIVE_LEXICON_GROUPS: &str = "active_lexicon_groups";
/// 句末移除标点集在配置文件中的键名；空串表示不处理，写入时已去空格去重
const KEY_STRIP_TRAILING_PUNCT: &str = "strip_trailing_punct";
/// 数字转换在配置文件中的键名；落盘标签见 `NumberConversion`，缺失或脏值回落不转换
const KEY_NUMBER_CONVERSION: &str = "number_conversion";
/// 拼音纠正在配置文件中的键名；总开关，默认关闭
const KEY_PINYIN_CORRECTION_ENABLED: &str = "pinyin_correction_enabled";
/// 拼音纠正选中规则在配置文件中的键名；值为规则 id 数组，脏 id 写入时过滤
const KEY_PINYIN_CORRECTION_RULES: &str = "pinyin_correction_rules";
/// 拼音纠正是否应用于识别在配置文件中的键名；默认开启
const KEY_PINYIN_CORRECTION_APPLY_RECOGNITION: &str = "pinyin_correction_apply_recognition";
/// 拼音纠正是否应用于指令在配置文件中的键名；默认开启
const KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE: &str = "pinyin_correction_apply_directive";
/// 配置落盘的规范键顺序：按分类分组，未知键由序列化器按字母序追加到末尾。
/// 新增配置键必须同步此清单（单测校验与 `write_entries` 的写入集合一致）。
const CONFIG_KEY_ORDER: &[&str] = &[
    // 元信息
    KEY_SCHEMA_VERSION,
    // 通用
    KEY_LOCALE,
    KEY_AUTO_START,
    KEY_REMEMBER_WINDOW,
    KEY_AUTO_CHECK_UPDATE,
    KEY_CLOSE_BEHAVIOR,
    // 托盘与悬浮指示
    KEY_TRAY_ENABLED,
    KEY_SHOW_RECORDING_INDICATOR,
    KEY_INDICATOR_POSITION,
    KEY_INDICATOR_MARGIN,
    KEY_INDICATOR_ACCENT,
    KEY_INDICATOR_OPACITY,
    KEY_INDICATOR_SHAPE,
    KEY_INDICATOR_THEME,
    KEY_INDICATOR_BORDER,
    // 快捷键
    KEY_SHORTCUT_QUICK_OPEN,
    KEY_SHORTCUT_VOICE,
    KEY_SHORTCUT_QUICK_LEXICON,
    KEY_SHORTCUT_DIRECTIVE,
    KEY_SHORTCUT_OUTPUT,
    KEY_SHORTCUT_PASTE_RESTORE,
    KEY_SHORTCUT_PASTE_SHORTCUT,
    // 词库与模型
    KEY_QUICK_LEXICON_GROUP,
    KEY_SHOW_QUICK_LEXICON_NOTICE,
    KEY_QUICK_LEXICON_NOTICE_DURATION_MS,
    KEY_SHOW_DIRECTIVE_NOTICE,
    KEY_ACTIVE_LEXICON_GROUPS,
    KEY_CUSTOM_MODEL_DIRS,
    // 识别与文本处理
    KEY_STRIP_TRAILING_PUNCT,
    KEY_NUMBER_CONVERSION,
    KEY_PINYIN_CORRECTION_ENABLED,
    KEY_PINYIN_CORRECTION_RULES,
    KEY_PINYIN_CORRECTION_APPLY_RECOGNITION,
    KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE,
    KEY_ASR_LANGUAGE,
    // 服务
    KEY_SERVICE_MODE,
    KEY_SERVICE_SELECTED_MODEL,
    KEY_SERVICE_SELECTED_DEVICE,
    KEY_SERVICE_SERVER_PATH,
    KEY_SERVICE_PORT,
    KEY_SERVICE_THREADS,
    KEY_SERVICE_PROVIDER,
];

/// 当前配置结构版本：与应用大版本对齐，仅大版本发布时递增并在迁移链补对应步骤
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// 悬浮指示间距（逻辑像素）允许的最小值
pub const INDICATOR_MARGIN_MIN: u16 = 0;
/// 悬浮指示间距（逻辑像素）允许的最大值
pub const INDICATOR_MARGIN_MAX: u16 = 256;
/// 悬浮指示间距默认值（逻辑像素）
pub const INDICATOR_MARGIN_DEFAULT: u16 = 64;
/// 悬浮指示背景不透明度（百分比）允许的最小值
pub const INDICATOR_OPACITY_MIN: u8 = 25;
/// 悬浮指示背景不透明度（百分比）允许的最大值
pub const INDICATOR_OPACITY_MAX: u8 = 100;
/// 悬浮指示背景不透明度默认值（百分比）
pub const INDICATOR_OPACITY_DEFAULT: u8 = 75;
/// 快捷收录提醒时长允许的最小值（毫秒）
pub const QUICK_LEXICON_NOTICE_MS_MIN: u16 = 1000;
/// 快捷收录提醒时长允许的最大值（毫秒）
pub const QUICK_LEXICON_NOTICE_MS_MAX: u16 = 3000;
/// 快捷收录提醒时长步长（毫秒）
pub const QUICK_LEXICON_NOTICE_MS_STEP: u16 = 500;
/// 快捷收录提醒时长默认值（毫秒）
pub const QUICK_LEXICON_NOTICE_MS_DEFAULT: u16 = 2000;

/// 录制指示开关的运行时缓存：worker 高频读取不查 store；`apply_runtime_effects` 同步更新
static SHOW_RECORDING_INDICATOR_CACHE: AtomicBool = AtomicBool::new(true);
/// 快捷词库收录提醒开关的运行时缓存：浮窗 worker 与收录路径高频读取不查 store
static SHOW_QUICK_LEXICON_NOTICE_CACHE: AtomicBool = AtomicBool::new(true);
/// 指令执行提醒开关的运行时缓存
static SHOW_DIRECTIVE_NOTICE_CACHE: AtomicBool = AtomicBool::new(true);
/// 提醒时长运行时缓存（毫秒，已对齐合法范围与步长；收录提醒与指令提醒共用）
static QUICK_LEXICON_NOTICE_MS_CACHE: AtomicU16 = AtomicU16::new(QUICK_LEXICON_NOTICE_MS_DEFAULT);
/// 悬浮指示位置运行时缓存：0 上方 / 1 下方
static INDICATOR_POSITION_CACHE: AtomicU8 = AtomicU8::new(IndicatorPosition::Bottom.as_u8());
/// 悬浮指示间距运行时缓存（逻辑像素，已夹紧到合法范围）
static INDICATOR_MARGIN_CACHE: AtomicU16 = AtomicU16::new(INDICATOR_MARGIN_DEFAULT);
/// 悬浮指示强调色运行时缓存
static INDICATOR_ACCENT_CACHE: AtomicU8 = AtomicU8::new(IndicatorAccent::SignalRed.as_u8());
/// 悬浮指示背景不透明度运行时缓存（百分比，已夹紧到合法范围）
static INDICATOR_OPACITY_CACHE: AtomicU8 = AtomicU8::new(INDICATOR_OPACITY_DEFAULT);
/// 悬浮指示圆角形态运行时缓存
static INDICATOR_SHAPE_CACHE: AtomicU8 = AtomicU8::new(IndicatorShape::Pill.as_u8());
/// 悬浮指示主题运行时缓存
static INDICATOR_THEME_CACHE: AtomicU8 = AtomicU8::new(IndicatorTheme::Dark.as_u8());
/// 悬浮指示描边开关运行时缓存
static INDICATOR_BORDER_CACHE: AtomicBool = AtomicBool::new(true);

/// 读取录制指示开关的运行时缓存（无 store 访问）
pub fn show_recording_indicator_cached() -> bool {
    SHOW_RECORDING_INDICATOR_CACHE.load(Ordering::Relaxed)
}

/// 同步录制指示开关的运行时缓存；启动时由 indicator 按持久化值初始化，更新走 `apply_runtime_effects`
pub fn set_show_recording_indicator_cached(enabled: bool) {
    SHOW_RECORDING_INDICATOR_CACHE.store(enabled, Ordering::Relaxed);
}

/// 读取快捷词库收录提醒开关的运行时缓存（无 store 访问）
pub fn show_quick_lexicon_notice_cached() -> bool {
    SHOW_QUICK_LEXICON_NOTICE_CACHE.load(Ordering::Relaxed)
}

/// 同步快捷词库收录提醒开关的运行时缓存
pub fn set_show_quick_lexicon_notice_cached(enabled: bool) {
    SHOW_QUICK_LEXICON_NOTICE_CACHE.store(enabled, Ordering::Relaxed);
}

/// 读取指令执行提醒开关的运行时缓存（无 store 访问）
pub fn show_directive_notice_cached() -> bool {
    SHOW_DIRECTIVE_NOTICE_CACHE.load(Ordering::Relaxed)
}

/// 同步指令执行提醒开关的运行时缓存
pub fn set_show_directive_notice_cached(enabled: bool) {
    SHOW_DIRECTIVE_NOTICE_CACHE.store(enabled, Ordering::Relaxed);
}

/// 读取提醒时长的运行时缓存（毫秒，收录提醒与指令提醒共用）
pub fn quick_lexicon_notice_duration_ms_cached() -> u16 {
    QUICK_LEXICON_NOTICE_MS_CACHE.load(Ordering::Relaxed)
}

/// 同步快捷词库收录提醒时长运行时缓存；写入前归一化到合法档位
pub fn set_quick_lexicon_notice_duration_ms_cached(duration_ms: u16) {
    QUICK_LEXICON_NOTICE_MS_CACHE.store(
        normalize_quick_lexicon_notice_ms(duration_ms),
        Ordering::Relaxed,
    );
}

/// 读取悬浮指示位置运行时缓存（无 store 访问）
pub fn indicator_position_cached() -> IndicatorPosition {
    IndicatorPosition::from_u8(INDICATOR_POSITION_CACHE.load(Ordering::Relaxed))
}

/// 同步悬浮指示位置运行时缓存
pub fn set_indicator_position_cached(position: IndicatorPosition) {
    INDICATOR_POSITION_CACHE.store(position.as_u8(), Ordering::Relaxed);
}

/// 读取悬浮指示间距运行时缓存（逻辑像素，合法范围 0..=256）
pub fn indicator_margin_cached() -> u16 {
    INDICATOR_MARGIN_CACHE.load(Ordering::Relaxed)
}

/// 同步悬浮指示间距运行时缓存；写入前夹紧到合法范围，避免异常值进入布局计算
pub fn set_indicator_margin_cached(margin: u16) {
    INDICATOR_MARGIN_CACHE.store(clamp_indicator_margin(margin), Ordering::Relaxed);
}

/// 读取悬浮指示强调色运行时缓存（无 store 访问）
pub fn indicator_accent_cached() -> IndicatorAccent {
    IndicatorAccent::from_u8(INDICATOR_ACCENT_CACHE.load(Ordering::Relaxed))
}

/// 同步悬浮指示强调色运行时缓存
pub fn set_indicator_accent_cached(accent: IndicatorAccent) {
    INDICATOR_ACCENT_CACHE.store(accent.as_u8(), Ordering::Relaxed);
}

/// 读取悬浮指示背景不透明度运行时缓存（百分比，合法范围 25..=100）
pub fn indicator_opacity_cached() -> u8 {
    INDICATOR_OPACITY_CACHE.load(Ordering::Relaxed)
}

/// 同步悬浮指示背景不透明度运行时缓存；写入前夹紧到合法范围
pub fn set_indicator_opacity_cached(opacity: u8) {
    INDICATOR_OPACITY_CACHE.store(clamp_indicator_opacity(opacity), Ordering::Relaxed);
}

/// 读取悬浮指示圆角形态运行时缓存（无 store 访问）
pub fn indicator_shape_cached() -> IndicatorShape {
    IndicatorShape::from_u8(INDICATOR_SHAPE_CACHE.load(Ordering::Relaxed))
}

/// 同步悬浮指示圆角形态运行时缓存
pub fn set_indicator_shape_cached(shape: IndicatorShape) {
    INDICATOR_SHAPE_CACHE.store(shape.as_u8(), Ordering::Relaxed);
}

/// 读取悬浮指示主题运行时缓存（无 store 访问）
pub fn indicator_theme_cached() -> IndicatorTheme {
    IndicatorTheme::from_u8(INDICATOR_THEME_CACHE.load(Ordering::Relaxed))
}

/// 同步悬浮指示主题运行时缓存
pub fn set_indicator_theme_cached(theme: IndicatorTheme) {
    INDICATOR_THEME_CACHE.store(theme.as_u8(), Ordering::Relaxed);
}

/// 读取悬浮指示描边开关运行时缓存（无 store 访问）
pub fn indicator_border_cached() -> bool {
    INDICATOR_BORDER_CACHE.load(Ordering::Relaxed)
}

/// 同步悬浮指示描边开关运行时缓存
pub fn set_indicator_border_cached(border: bool) {
    INDICATOR_BORDER_CACHE.store(border, Ordering::Relaxed);
}

/// 把间距夹紧到 `INDICATOR_MARGIN_MIN..=INDICATOR_MARGIN_MAX`
fn clamp_indicator_margin(margin: u16) -> u16 {
    margin.clamp(INDICATOR_MARGIN_MIN, INDICATOR_MARGIN_MAX)
}

/// 把背景不透明度夹紧到 `INDICATOR_OPACITY_MIN..=INDICATOR_OPACITY_MAX`
fn clamp_indicator_opacity(opacity: u8) -> u8 {
    opacity.clamp(INDICATOR_OPACITY_MIN, INDICATOR_OPACITY_MAX)
}

/// 悬浮指示位置：落盘值为 `snake_case`，未知值回落下方（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorPosition {
    /// 屏幕工作区上方
    Top,
    /// 屏幕工作区下方（默认）
    #[default]
    Bottom,
}

impl IndicatorPosition {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// 运行时缓存编码：0 上方 / 1 下方
    const fn as_u8(self) -> u8 {
        match self {
            Self::Top => 0,
            Self::Bottom => 1,
        }
    }

    /// 从缓存编码恢复；未知值回落下方
    const fn from_u8(value: u8) -> Self {
        if value == 0 { Self::Top } else { Self::Bottom }
    }

    /// 容错解析位置标签：未知或空标签一律回落下方
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "top" => Self::Top,
            _ => Self::default(),
        }
    }
}

/// 悬浮指示强调色：落盘值为 `snake_case`，未知值回落信号红（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorAccent {
    /// Signal Red：默认，与应用指示语义一致
    #[default]
    SignalRed,
    /// 琥珀
    Amber,
    /// 天蓝
    Sky,
    /// 翡翠
    Emerald,
    /// 紫罗兰
    Violet,
}

impl IndicatorAccent {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SignalRed => "signal_red",
            Self::Amber => "amber",
            Self::Sky => "sky",
            Self::Emerald => "emerald",
            Self::Violet => "violet",
        }
    }

    /// 运行时缓存编码
    const fn as_u8(self) -> u8 {
        match self {
            Self::SignalRed => 0,
            Self::Amber => 1,
            Self::Sky => 2,
            Self::Emerald => 3,
            Self::Violet => 4,
        }
    }

    /// 从缓存编码恢复；未知值回落默认
    const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Amber,
            2 => Self::Sky,
            3 => Self::Emerald,
            4 => Self::Violet,
            _ => Self::SignalRed,
        }
    }

    /// 容错解析强调色标签：未知或空标签一律回落信号红
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "amber" => Self::Amber,
            "sky" => Self::Sky,
            "emerald" => Self::Emerald,
            "violet" => Self::Violet,
            _ => Self::default(),
        }
    }
}

/// 悬浮指示圆角形态：落盘值为 `snake_case`，未知值回落胶囊（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorShape {
    /// 胶囊圆角（默认）
    #[default]
    Pill,
    /// 12px 圆角矩形
    Rounded,
    /// 直角矩形
    Square,
}

impl IndicatorShape {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pill => "pill",
            Self::Rounded => "rounded",
            Self::Square => "square",
        }
    }

    /// 运行时缓存编码
    const fn as_u8(self) -> u8 {
        match self {
            Self::Pill => 0,
            Self::Rounded => 1,
            Self::Square => 2,
        }
    }

    /// 从缓存编码恢复；未知值回落默认
    const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Rounded,
            2 => Self::Square,
            _ => Self::Pill,
        }
    }

    /// 容错解析圆角形态标签：未知或空标签一律回落胶囊
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "rounded" => Self::Rounded,
            "square" => Self::Square,
            _ => Self::default(),
        }
    }
}

/// 悬浮指示主题：落盘值为 `snake_case`，未知值回落深色（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorTheme {
    /// 深色石墨底（默认），沿用固定 HUD 外观
    #[default]
    Dark,
    /// 浅色底，适合明亮桌面背景
    Light,
    /// 跟随系统深浅（前端按 `prefers-color-scheme` 解析）
    System,
}

impl IndicatorTheme {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    /// 运行时缓存编码
    const fn as_u8(self) -> u8 {
        match self {
            Self::Dark => 0,
            Self::Light => 1,
            Self::System => 2,
        }
    }

    /// 从缓存编码恢复；未知值回落默认
    const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Light,
            2 => Self::System,
            _ => Self::Dark,
        }
    }

    /// 容错解析主题标签：未知或空标签一律回落深色
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "light" => Self::Light,
            "system" => Self::System,
            _ => Self::default(),
        }
    }
}

/// 启动时把悬浮指示相关持久化配置一次性写入运行时缓存（仅 indicator 初始化调用）
pub fn seed_indicator_cache(app: &tauri::AppHandle) {
    set_show_recording_indicator_cached(load_show_recording_indicator(app));
    set_show_quick_lexicon_notice_cached(load_show_quick_lexicon_notice(app));
    set_show_directive_notice_cached(load_show_directive_notice(app));
    set_quick_lexicon_notice_duration_ms_cached(load_quick_lexicon_notice_duration_ms(app));
    set_indicator_position_cached(load_indicator_position(app));
    set_indicator_margin_cached(load_indicator_margin(app));
    set_indicator_accent_cached(load_indicator_accent(app));
    set_indicator_opacity_cached(load_indicator_opacity(app));
    set_indicator_shape_cached(load_indicator_shape(app));
    set_indicator_theme_cached(load_indicator_theme(app));
    set_indicator_border_cached(load_indicator_border(app));
}

/// 关闭窗口行为：落盘值为 `snake_case` 字符串，未知一律回落弹窗提示
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    #[default]
    Prompt,
    Exit,
    MinimizeToTray,
}

impl CloseBehavior {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::Exit => "exit",
            Self::MinimizeToTray => "minimize_to_tray",
        }
    }

    /// 容错解析关闭行为标签：未知或空标签一律回落弹窗提示
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "exit" => Self::Exit,
            "minimize_to_tray" => Self::MinimizeToTray,
            _ => Self::default(),
        }
    }
}

/// 识别语言：落盘值为 `snake_case` 字符串，未知值回落默认（中文）
///
/// 语义值在这里统一，各模型族的实际参数名由 `features::asr` 映射
/// （`SenseVoice` 用 `zh`、`FunASR` Nano 用 `中文`、`Qwen3-ASR` 用 `Chinese`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AsrLanguage {
    /// 跟随音频自动判定
    Auto,
    /// 统一按中文解码（不做翻译）
    #[default]
    Chinese,
}

impl AsrLanguage {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Chinese => "chinese",
        }
    }

    /// 容错解析识别语言标签：未知或空标签一律回落默认（中文）
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "auto" => Self::Auto,
            _ => Self::default(),
        }
    }
}

/// 服务模式：落盘值为 `snake_case` 字符串，未知值回落内部服务
///
/// 内部模式用应用内嵌的 `sherpa-onnx` 识别器；外部模式拉起用户指定的
/// `sherpa-onnx-offline-websocket-server` 进程并经本机回环转写（GPU 加速走这里）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceMode {
    /// 应用内嵌识别器：默认选项，开箱即用
    #[default]
    Internal,
    /// 用户本机的外部服务进程：需另配程序路径与端口
    External,
}

impl ServiceMode {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Internal => "internal",
            Self::External => "external",
        }
    }

    /// 容错解析服务模式标签：未知或空标签一律回落内部服务
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "external" => Self::External,
            _ => Self::default(),
        }
    }
}

/// 外部服务的推理后端：落盘值为小写字符串，未知值回落 CPU
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceProvider {
    /// CPU 推理：默认选项，全平台可用
    #[default]
    Cpu,
    /// NVIDIA CUDA 推理：需外部服务程序自带 CUDA 支持
    Cuda,
    /// Apple `CoreML` 推理：仅 macOS 有效
    Coreml,
}

impl ServiceProvider {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Cuda => "cuda",
            Self::Coreml => "coreml",
        }
    }

    /// 容错解析推理后端标签：未知或空标签一律回落 CPU
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "cuda" => Self::Cuda,
            "coreml" => Self::Coreml,
            _ => Self::default(),
        }
    }
}

/// 快捷键语音识别结果的输出方式：落盘值为 `snake_case` 字符串；
/// 缺键回落默认（粘贴），未知标签与非字符串一律回落写入剪贴板（脏值永不触发注入）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutOutput {
    /// 模拟输入法：Unicode 逐字注入（等价于 demo 的 `SendInput` 做法）
    Ime,
    /// 写入剪贴板：全平台可用
    Clipboard,
    /// 模拟粘贴：先写剪贴板再发粘贴键，默认选项
    #[default]
    Paste,
}

impl ShortcutOutput {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ime => "ime",
            Self::Clipboard => "clipboard",
            Self::Paste => "paste",
        }
    }

    /// 容错解析输出方式标签：未知一律回落写入剪贴板，不走默认（脏值永不触发注入）
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "ime" => Self::Ime,
            "paste" => Self::Paste,
            _ => Self::Clipboard,
        }
    }
}

/// 模拟粘贴快捷键组合：落盘值为 `snake_case` 字符串；
/// 缺键与脏值一律回落默认（`Ctrl+V`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PasteShortcut {
    /// `Ctrl+V`：默认选项
    #[default]
    CtrlV,
    /// `Ctrl+Shift+V`：部分应用的无格式粘贴
    CtrlShiftV,
}

impl PasteShortcut {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CtrlV => "ctrl_v",
            Self::CtrlShiftV => "ctrl_shift_v",
        }
    }

    /// 容错解析粘贴组合标签：未知一律回落默认
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "ctrl_shift_v" => Self::CtrlShiftV,
            _ => Self::default(),
        }
    }
}

/// 识别文本的数字呈现形式：落盘值为 `snake_case` 字符串；
/// 缺键、类型不符或未知标签一律回落不转换
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NumberConversion {
    /// 不做转换：默认选项，后处理跳过数字转换
    #[default]
    Off,
    /// 中文数字（含大小写）一律转阿拉伯数字
    Digits,
    /// 数字一律转中文小写（一二三…）
    ChineseLower,
    /// 数字一律转中文大写（壹贰叁…）
    ChineseUpper,
}

impl NumberConversion {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Digits => "digits",
            Self::ChineseLower => "chinese_lower",
            Self::ChineseUpper => "chinese_upper",
        }
    }

    /// 容错解析数字转换标签：未知或空标签一律回落不转换
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "digits" => Self::Digits,
            "chinese_lower" => Self::ChineseLower,
            "chinese_upper" => Self::ChineseUpper,
            _ => Self::default(),
        }
    }
}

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

/// 外部服务端口的默认值：与 `sherpa-onnx-offline-websocket-server` 的 `--port` 默认一致
const fn default_service_port() -> u16 {
    6006
}

/// 拼音纠正应用范围开关的默认值：启用后默认识别与指令都生效
const fn default_pinyin_correction_apply() -> bool {
    true
}

/// 系统托盘开关的默认值：开箱即见托盘
const fn default_tray_enabled() -> bool {
    true
}

/// 录制/识别悬浮指示开关的默认值：开箱即显示指示
const fn default_show_recording_indicator() -> bool {
    true
}

/// 录制/识别悬浮指示位置的默认值：下方
const fn default_indicator_position() -> IndicatorPosition {
    IndicatorPosition::Bottom
}

/// 录制/识别悬浮指示间距的默认值：64 逻辑像素
const fn default_indicator_margin() -> u16 {
    INDICATOR_MARGIN_DEFAULT
}

/// 录制/识别悬浮指示强调色的默认值：Signal Red
const fn default_indicator_accent() -> IndicatorAccent {
    IndicatorAccent::SignalRed
}

/// 录制/识别悬浮指示背景不透明度的默认值：75%
const fn default_indicator_opacity() -> u8 {
    INDICATOR_OPACITY_DEFAULT
}

/// 录制/识别悬浮指示圆角形态的默认值：胶囊
const fn default_indicator_shape() -> IndicatorShape {
    IndicatorShape::Pill
}

/// 录制/识别悬浮指示主题的默认值：深色
const fn default_indicator_theme() -> IndicatorTheme {
    IndicatorTheme::Dark
}

/// 录制/识别悬浮指示描边开关的默认值：开启
const fn default_indicator_border() -> bool {
    true
}

/// 快捷词库目标分组的默认值：全局分组（恒存在，无需校验）
fn default_quick_lexicon_group() -> String {
    crate::cores::lexicon::GLOBAL_GROUP_ID.to_owned()
}

/// 快捷词库收录提醒的默认值：开启
const fn default_show_quick_lexicon_notice() -> bool {
    true
}

/// 快捷词库收录提醒时长的默认值：2 秒
const fn default_quick_lexicon_notice_duration_ms() -> u16 {
    QUICK_LEXICON_NOTICE_MS_DEFAULT
}

/// 指令执行提醒的默认值：开启
const fn default_show_directive_notice() -> bool {
    true
}

/// 把收录提醒时长归一到合法范围并对齐到最近步长档位
fn normalize_quick_lexicon_notice_ms(raw: u16) -> u16 {
    let clamped = raw.clamp(QUICK_LEXICON_NOTICE_MS_MIN, QUICK_LEXICON_NOTICE_MS_MAX);
    let aligned = ((u32::from(clamped) + u32::from(QUICK_LEXICON_NOTICE_MS_STEP) / 2)
        / u32::from(QUICK_LEXICON_NOTICE_MS_STEP))
        * u32::from(QUICK_LEXICON_NOTICE_MS_STEP);
    let normalized = u16::try_from(aligned).unwrap_or(QUICK_LEXICON_NOTICE_MS_DEFAULT);
    normalized.clamp(QUICK_LEXICON_NOTICE_MS_MIN, QUICK_LEXICON_NOTICE_MS_MAX)
}

/// 容错解析指令执行提醒开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
fn de_show_directive_notice<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or(default_show_directive_notice()))
}

/// 容错解析快捷词库收录提醒时长：经 `serde_json::Value` 中转，非数字或越界数据归一化到合法档位
fn de_quick_lexicon_notice_duration_ms<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_quick_lexicon_notice_duration_ms(Some(&value)))
}

/// 收录提醒时长的唯一解析口径：缺键/非无符号整数回落默认，其余归一化
fn parse_quick_lexicon_notice_duration_ms(value: Option<&Value>) -> u16 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u16::try_from(raw).ok())
        .map_or_else(
            default_quick_lexicon_notice_duration_ms,
            normalize_quick_lexicon_notice_ms,
        )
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

/// 容错解析界面语言：经 `serde_json::Value` 中转，非字符串或未知标签一律回落默认值
fn de_locale<'de, D>(deserializer: D) -> Result<Locale, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map_or_default(Locale::parse))
}

/// 容错解析识别语言：经 `serde_json::Value` 中转，非字符串或未知标签一律回落默认值（中文）
fn de_asr_language<'de, D>(deserializer: D) -> Result<AsrLanguage, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_asr_language(Some(&value)))
}

/// 识别语言标签的唯一转换口径：缺失、非字符串或未知标签一律回落默认（中文）
fn parse_asr_language(value: Option<&Value>) -> AsrLanguage {
    value
        .and_then(Value::as_str)
        .map_or_else(AsrLanguage::default, AsrLanguage::parse)
}

/// 容错解析服务模式：经 `serde_json::Value` 中转，非字符串或未知标签一律回落内部服务
fn de_service_mode<'de, D>(deserializer: D) -> Result<ServiceMode, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_mode(Some(&value)))
}

/// 服务模式标签的唯一转换口径：缺失、非字符串或未知标签一律回落内部服务
fn parse_service_mode(value: Option<&Value>) -> ServiceMode {
    value
        .and_then(Value::as_str)
        .map_or_else(ServiceMode::default, ServiceMode::parse)
}

/// 容错解析选中识别模型 id：经 `serde_json::Value` 中转，非字符串一律回落空串
fn de_service_selected_model<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_trimmed_string(Some(&value)))
}

/// 容错解析选中录音设备 id：经 `serde_json::Value` 中转，非字符串一律回落空串
fn de_service_selected_device<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_trimmed_string(Some(&value)))
}

/// 可选字符串配置的唯一转换口径：缺失或非字符串回落空串，其余 trim 后保留
fn parse_trimmed_string(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .map_or_default(|raw| raw.trim().to_owned())
}

/// 容错解析外部服务程序路径：经 `serde_json::Value` 中转，非字符串一律回落空串
fn de_service_server_path<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_server_path(Some(&value)))
}

/// 服务程序路径的唯一转换口径：缺失或非字符串回落空串，其余 trim 后原样保留
fn parse_service_server_path(value: Option<&Value>) -> String {
    parse_trimmed_string(value)
}

/// 容错解析外部服务端口：经 `serde_json::Value` 中转，非 `u16` 或 `0` 一律回落默认端口
fn de_service_port<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_port(Some(&value)))
}

/// 服务端口的唯一转换口径：缺失、非数字、超 `u16` 范围或 `0` 一律回落默认端口
fn parse_service_port(value: Option<&Value>) -> u16 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u16::try_from(raw).ok())
        .filter(|port| *port != 0)
        .unwrap_or_else(default_service_port)
}

/// 容错解析外部服务线程数：经 `serde_json::Value` 中转，非数字一律回落 `0`（自动）
fn de_service_threads<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_threads(Some(&value)))
}

/// 服务线程数的唯一转换口径：缺失、非数字或超 `u32` 范围一律回落 `0`（自动）
fn parse_service_threads(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u32::try_from(raw).ok())
        .unwrap_or_default()
}

/// 容错解析外部服务推理后端：经 `serde_json::Value` 中转，非字符串或未知标签一律回落 CPU
fn de_service_provider<'de, D>(deserializer: D) -> Result<ServiceProvider, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_service_provider(Some(&value)))
}

/// 推理后端标签的唯一转换口径：缺失、非字符串或未知标签一律回落 CPU
fn parse_service_provider(value: Option<&Value>) -> ServiceProvider {
    value
        .and_then(Value::as_str)
        .map_or_else(ServiceProvider::default, ServiceProvider::parse)
}

/// 容错解析开机自启：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`false`）
fn de_auto_start<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析记住窗口状态：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`false`）
fn de_remember_window<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析自动检查更新：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`false`）
fn de_auto_check_update<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析系统托盘开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
fn de_tray_enabled<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or(default_tray_enabled()))
}

/// 容错解析录制/识别悬浮指示开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
fn de_show_recording_indicator<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_bool()
        .unwrap_or(default_show_recording_indicator()))
}

/// 容错解析快捷词库收录提醒开关：经 `serde_json::Value` 中转，非布尔值一律回落默认值（`true`）
fn de_show_quick_lexicon_notice<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_bool()
        .unwrap_or(default_show_quick_lexicon_notice()))
}

/// 容错解析悬浮指示位置：经 `serde_json::Value` 中转，非字符串或未知标签回落下方
fn de_indicator_position<'de, D>(deserializer: D) -> Result<IndicatorPosition, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_position(Some(&value)))
}

/// 悬浮指示位置的唯一转换口径：缺失、非字符串或未知标签回落下方
fn parse_indicator_position(value: Option<&Value>) -> IndicatorPosition {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorPosition::default, IndicatorPosition::parse)
}

/// 容错解析悬浮指示间距：经 `serde_json::Value` 中转，数值夹紧到合法范围，其余回落默认
fn de_indicator_margin<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_margin(Some(&value)))
}

/// 悬浮指示间距的唯一转换口径：缺键/非数字回落默认；数值夹紧到 0..=256
fn parse_indicator_margin(value: Option<&Value>) -> u16 {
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
fn de_indicator_accent<'de, D>(deserializer: D) -> Result<IndicatorAccent, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_accent(Some(&value)))
}

/// 悬浮指示强调色的唯一转换口径：缺失、非字符串或未知标签回落信号红
fn parse_indicator_accent(value: Option<&Value>) -> IndicatorAccent {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorAccent::default, IndicatorAccent::parse)
}

/// 容错解析悬浮指示背景不透明度：经 `serde_json::Value` 中转，数值夹紧到 25..=100，其余回落默认
fn de_indicator_opacity<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_opacity(Some(&value)))
}

/// 悬浮指示背景不透明度的唯一转换口径：缺键/非数字回落默认；数值夹紧到 25..=100
fn parse_indicator_opacity(value: Option<&Value>) -> u8 {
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
fn de_indicator_shape<'de, D>(deserializer: D) -> Result<IndicatorShape, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_shape(Some(&value)))
}

/// 悬浮指示圆角形态的唯一转换口径：缺失、非字符串或未知标签回落胶囊
fn parse_indicator_shape(value: Option<&Value>) -> IndicatorShape {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorShape::default, IndicatorShape::parse)
}

/// 容错解析悬浮指示主题：经 `serde_json::Value` 中转，非字符串或未知标签回落深色
fn de_indicator_theme<'de, D>(deserializer: D) -> Result<IndicatorTheme, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_indicator_theme(Some(&value)))
}

/// 悬浮指示主题的唯一转换口径：缺失、非字符串或未知标签回落深色
fn parse_indicator_theme(value: Option<&Value>) -> IndicatorTheme {
    value
        .and_then(Value::as_str)
        .map_or_else(IndicatorTheme::default, IndicatorTheme::parse)
}

/// 容错解析悬浮指示描边开关：经 `serde_json::Value` 中转，非布尔值回落开启（`true`）
fn de_indicator_border<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or(default_indicator_border()))
}

/// 容错解析关闭窗口行为：经 `serde_json::Value` 中转，非字符串或未知标签一律回落默认值
fn de_close_behavior<'de, D>(deserializer: D) -> Result<CloseBehavior, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map_or_default(CloseBehavior::parse))
}

/// 容错解析快速打开快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
fn de_shortcut_quick_open<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析语音识别快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
fn de_shortcut_voice<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析快捷词库快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
fn de_shortcut_quick_lexicon<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析指令快捷键：经 `serde_json::Value` 中转，非字符串一律回落空字符串（禁用）
fn de_shortcut_directive<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).map_or_default(str::to_owned))
}

/// 容错解析快捷词库目标分组：空白与非字符串一律回落全局分组
fn de_quick_lexicon_group<'de, D>(deserializer: D) -> Result<String, D::Error>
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
fn de_shortcut_output<'de, D>(deserializer: D) -> Result<ShortcutOutput, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .map_or(ShortcutOutput::Clipboard, ShortcutOutput::parse))
}

/// 容错解析粘贴恢复开关：经 `serde_json::Value` 中转，非布尔值一律回落 `false`（保持覆盖）
fn de_shortcut_paste_restore<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析粘贴组合：未知标签与非字符串一律回落默认；缺键走字段默认值
fn de_shortcut_paste_shortcut<'de, D>(deserializer: D) -> Result<PasteShortcut, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .map_or_else(PasteShortcut::default, PasteShortcut::parse))
}

/// 容错解析句末移除标点集：经 `serde_json::Value` 中转，非字符串一律回落空串（不处理）
fn de_strip_trailing_punct<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().map_or_default(str::to_owned))
}

/// 容错解析数字转换：经 `serde_json::Value` 中转，非字符串或未知标签一律回落不转换
fn de_number_conversion<'de, D>(deserializer: D) -> Result<NumberConversion, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_str()
        .map_or_else(NumberConversion::default, NumberConversion::parse))
}

/// 标点集归一化：去空白、去重（保首次序）；写入侧唯一口径，纯函数可单测
fn normalize_punct_set(raw: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    raw.chars()
        .filter(|c| !c.is_whitespace())
        .filter(|c| seen.insert(*c))
        .collect()
}

/// 容错解析拼音纠正总开关：经 `serde_json::Value` 中转，非布尔值一律回落 `false`（关闭）
fn de_pinyin_correction_enabled<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or_default())
}

/// 容错解析拼音纠正选中规则：经 `serde_json::Value` 中转，非数组一律回落空数组；
/// 逐项只保留 trim 后非空的已知规则 id（保首次序去重）
fn de_pinyin_correction_rules<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_pinyin_correction_rules(Some(&value)))
}

/// 选中规则 id 列表的唯一转换口径：缺失、非数组一律回落空数组
fn parse_pinyin_correction_rules(value: Option<&Value>) -> Vec<String> {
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
fn de_pinyin_correction_apply<'de, D>(deserializer: D) -> Result<bool, D::Error>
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
fn de_custom_model_dirs<'de, D>(deserializer: D) -> Result<HashMap<String, String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_custom_model_dirs(Some(&value)))
}

/// 用户指定目录映射的唯一转换口径：缺失、非对象一律回落空映射；
/// 逐项只保留 trim 后非空的值，路径是否绝对由写入入口校验
fn parse_custom_model_dirs(value: Option<&Value>) -> HashMap<String, String> {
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
fn de_active_lexicon_groups<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_active_lexicon_groups(Some(&value)))
}

/// 生效分组 id 列表的唯一转换口径：缺失、非数组一律回落空数组（仅全局组生效）
fn parse_active_lexicon_groups(value: Option<&Value>) -> Vec<String> {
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
fn de_schema_version<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(parse_schema_version(Some(&value)))
}

/// 版本键原始值到 `u32` 的唯一转换口径：缺失、非无符号整数、超 `u32` 范围一律回落 `0`
fn parse_schema_version(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_u64)
        .and_then(|raw| u32::try_from(raw).ok())
        .unwrap_or_default()
}

/// 启动装配：先把磁盘配置迁移到当前结构版本，再确定运行时语言、开机自启与窗口状态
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
fn show_windows(app: &tauri::AppHandle) {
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
fn show_windows(_app: &tauri::AppHandle) {}

/// 仅恢复主窗口状态；插件已跳过 `main` 的启动自动恢复，其余窗口无视用户开关照常由插件恢复，
/// 此处不碰它们。关闭记住窗口开关不删除已存快照（插件无公开清理接口），重开后恢复陈旧几何
/// 为已知残留，接受此行为。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn restore_windows(app: &tauri::AppHandle) {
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
fn restore_windows(_app: &tauri::AppHandle) {}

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
fn load_locale(app: &tauri::AppHandle) -> Option<Locale> {
    read_key(app, KEY_LOCALE)?.as_str().map(Locale::parse)
}

/// 读取持久化的识别语言；未设置、类型不符或无法识别时回落中文
///
/// 服务启动热路径走此单键读取，不拉全量 `load_config`
pub fn load_asr_language(app: &tauri::AppHandle) -> AsrLanguage {
    parse_asr_language(read_key(app, KEY_ASR_LANGUAGE).as_ref())
}

/// 读取持久化的开机自启；未设置或类型不符时回落默认值（`false`）
fn load_auto_start(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_AUTO_START)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的记住窗口状态；未设置或类型不符时回落默认值（`false`）
fn load_remember_window(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_REMEMBER_WINDOW)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的自动检查更新；未设置或类型不符时回落默认值（`false`）
fn load_auto_check_update(app: &tauri::AppHandle) -> bool {
    read_key(app, KEY_AUTO_CHECK_UPDATE)
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

/// 读取持久化的系统托盘开关；未设置或类型不符时回落默认值（`true`）
fn load_tray_enabled(app: &tauri::AppHandle) -> bool {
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
fn load_close_behavior(app: &tauri::AppHandle) -> CloseBehavior {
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
fn load_shortcut_output(app: &tauri::AppHandle) -> ShortcutOutput {
    read_key(app, KEY_SHORTCUT_OUTPUT).map_or_else(ShortcutOutput::default, |value| {
        value
            .as_str()
            .map_or(ShortcutOutput::Clipboard, ShortcutOutput::parse)
    })
}

/// 读取持久化的粘贴恢复开关；未设置或类型不符时回落 `false`（保持覆盖）
fn load_shortcut_paste_restore(app: &tauri::AppHandle) -> bool {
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
fn load_schema_version(app: &tauri::AppHandle) -> u32 {
    parse_schema_version(read_key(app, KEY_SCHEMA_VERSION).as_ref())
}

/// 配置写互斥：`update` 的读-改-写非原子，`tauri::command` 可并发执行，
///
/// 无锁时两路更新交错即后写覆盖先写（`lost update`），此处以进程内锁串行化。
/// 加锁点收敛在 `update` / `save_locale` / `migrate` 三个入口，内部函数
/// （`apply_patch` / `migrate_inner` / `persist_diff`）一律不加锁，
/// 避免重复加锁自死锁——新增写入路径必须走这三个入口之一。
fn config_write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// 取写锁；锁毒化时记日志后继续（`store.save()` 是原子写盘，半写风险低）
fn lock_config() -> std::sync::MutexGuard<'static, ()> {
    config_write_lock().lock().unwrap_or_else(|poison| {
        log::error!("config write lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 应用局部更新并执行副作用，返回写后的最新配置。
/// 返回写后值是刻意的：前端据此回写内存态，无需再读一次，也就不会持陈旧值。
/// 开机自启先同步操作系统再落盘：落盘失败时回滚操作系统状态，整条命令失败，内存不动。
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
fn validate_service_server_path(patch: &ConfigPatch) -> anyhow::Result<()> {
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
fn coerce_patch(before: &Config, patch: &ConfigPatch) -> ConfigPatch {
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
fn wants_autostart_sync(patch: &ConfigPatch, current: bool) -> Option<bool> {
    patch.auto_start.filter(|target| *target != current)
}

/// 把开机自启状态同步到操作系统；移动端无此依赖，直接视为成功
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn sync_autostart(app: &tauri::AppHandle, enabled: bool) -> anyhow::Result<()> {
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
fn sync_autostart(_app: &tauri::AppHandle, _enabled: bool) -> anyhow::Result<()> {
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
fn reset_patch() -> ConfigPatch {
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
fn save_locale(app: &tauri::AppHandle, locale: Locale) -> anyhow::Result<()> {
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
fn apply_runtime_effects(app: &tauri::AppHandle, before: &Config, after: &Config) {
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
fn apply_locale(locale: Locale) {
    rust_i18n::set_locale(locale.as_str());
}

/// 语言是否需要重新应用到运行时
fn needs_locale_apply(before: &Config, after: &Config) -> bool {
    before.locale != after.locale
}

/// 逐键写入补丁：只写提交的键 + 版本号，不做整包覆盖。
/// 调用方必须已持 `lock_config` 守卫（当前为 `update` / `save_locale`），本函数不重复加锁。
fn apply_patch(app: &tauri::AppHandle, patch: &ConfigPatch) -> anyhow::Result<()> {
    let store = open_config_store(app)?;
    for (key, value) in write_entries(patch) {
        store.set(key, value);
    }
    store.save()?;
    Ok(())
}

/// 补丁对应的待写键值对：**唯一的写入清单**，`apply_patch` 与测试共用
fn write_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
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
fn write_quick_lexicon_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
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
fn write_tray_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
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
fn write_asr_service_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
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
fn write_pinyin_correction_entries(patch: &ConfigPatch) -> Vec<(&'static str, Value)> {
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
struct OrderedConfig<'a> {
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
fn serialize_config(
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
fn open_config_store(app: &tauri::AppHandle) -> anyhow::Result<Arc<Store<tauri::Wry>>> {
    app.store_builder(STORE_FILE)
        .serialize(serialize_config)
        .build()
        .context(format!("failed to open {STORE_FILE}"))
}

/// 读取某个键的原始值；打开配置文件失败时记日志并返回 `None`（读路径一律不阻断）。
///
/// 注意：`update` / `setup` 的决策路径不依赖此回落——`update` 在存储不可用时直接失败，
/// `setup` 在存储不可用时跳过自启 enforcement，避免基于全默认快照误决策。
fn read_key(app: &tauri::AppHandle, key: &str) -> Option<Value> {
    let store = match open_config_store(app) {
        Ok(store) => store,
        Err(err) => {
            log::warn!("failed to open {STORE_FILE}: {err:#}");
            return None;
        }
    };
    store.get(key)
}

/// 配置迁移步骤：把快照从 `MIGRATIONS` 的索引版本升到索引 + 1，就地修改。
/// 纯函数、不依赖 Tauri 运行时，可脱离 store 单测；未识别键原样保留。
type Migration = fn(&mut Map<String, Value>);

/// 迁移链：索引即源版本号，长度必须等于 `CURRENT_SCHEMA_VERSION`
const MIGRATIONS: &[Migration] = &[migrate_v0_to_v1];

/// v0 → v1：引入结构版本键，并把早期写坏的 `locale` 就地规整为合法标签，
/// 使磁盘值与运行时读取语义一致（读取侧本就经 `Locale::parse` 容错）
fn migrate_v0_to_v1(map: &mut Map<String, Value>) {
    if let Some(raw) = map.get(KEY_LOCALE).and_then(Value::as_str) {
        map.insert(
            KEY_LOCALE.to_owned(),
            Value::from(Locale::parse(raw).as_str()),
        );
    }
}

/// 读取快照里的结构版本；缺失或脏值一律视为 `0`
fn schema_version_of(map: &Map<String, Value>) -> u32 {
    parse_schema_version(map.get(KEY_SCHEMA_VERSION))
}

/// 把快照升到当前版本；返回是否需要写回磁盘
fn migrate_snapshot(map: &mut Map<String, Value>) -> bool {
    if map.is_empty() {
        // 全新安装没有存量可迁移；首次真实写入自会带上版本号
        return false;
    }

    let from = schema_version_of(map);
    log::debug!("config schema v{from}, supported v{CURRENT_SCHEMA_VERSION}");
    if from > CURRENT_SCHEMA_VERSION {
        log::warn!(
            "config schema v{from} is newer than supported v{CURRENT_SCHEMA_VERSION}, leaving it untouched"
        );
        return false;
    }
    if from == CURRENT_SCHEMA_VERSION {
        return false;
    }

    for migration in MIGRATIONS.iter().skip(from as usize) {
        migration(map);
    }
    map.insert(
        KEY_SCHEMA_VERSION.to_owned(),
        Value::from(CURRENT_SCHEMA_VERSION),
    );
    true
}

/// 启动迁移：把磁盘上的配置升到当前结构版本（加锁入口）。
pub fn migrate(app: &tauri::AppHandle) {
    let _guard = lock_config();
    migrate_inner(app);
}

/// 启动迁移（无锁内部实现，调用方必须已持 `lock_config` 守卫）。
///
/// 首次落库会直接写上当前版本号，迁移必须跑在任何写入之前，否则旧盘再也升不上来。
/// `update` 内已幂等调用，此处供 `setup` 首行调用。
fn migrate_inner(app: &tauri::AppHandle) {
    let store = match open_config_store(app) {
        Ok(store) => store,
        Err(err) => {
            log::warn!("failed to open {STORE_FILE}: {err:#}");
            return;
        }
    };

    let before: Map<String, Value> = store.entries().into_iter().collect();
    let mut after = before.clone();
    if !migrate_snapshot(&mut after) {
        return;
    }

    log::info!("migrating {STORE_FILE} to schema v{CURRENT_SCHEMA_VERSION}");
    if let Err(err) = persist_diff(&store, &before, &after) {
        log::warn!("failed to persist migrated config: {err:#}");
    }
}

/// 只写回迁移改动过的键、删除被移除的键，未触碰的未知键保持原样
fn persist_diff<R: Runtime>(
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

/// 探测操作系统语言（BCP-47），失败或无法识别时回落默认语言
fn detect_locale() -> Locale {
    tauri_plugin_os::locale().map_or_else(Locale::default, |raw| Locale::parse(&raw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 取键值对清单里的键，便于断言写入覆盖面
    fn keys_of(entries: &[(&'static str, Value)]) -> Vec<&'static str> {
        entries.iter().map(|(key, _)| *key).collect()
    }

    #[test]
    fn defaults_to_english() {
        let config = Config::default();
        assert_eq!(config.locale, Locale::En);
        assert!(!config.auto_start);
        assert!(!config.remember_window);
        assert!(!config.auto_check_update);
        assert_eq!(config.shortcut_quick_open, "");
        assert_eq!(config.shortcut_voice, "");
        assert_eq!(config.shortcut_quick_lexicon, "");
        assert_eq!(config.shortcut_directive, "");
        assert_eq!(config.quick_lexicon_group, "global");
        assert_eq!(config.shortcut_output, ShortcutOutput::Paste);
        assert!(!config.shortcut_paste_restore);
        assert_eq!(config.shortcut_paste_shortcut, PasteShortcut::CtrlV);
        assert!(config.custom_model_dirs.is_empty());
        assert_eq!(config.active_lexicon_groups.len(), 0);
        assert_eq!(config.strip_trailing_punct, "");
        assert_eq!(config.number_conversion, NumberConversion::Off);
        assert!(!config.pinyin_correction_enabled);
        assert_eq!(config.pinyin_correction_rules.len(), 0);
        assert!(config.pinyin_correction_apply_recognition);
        assert!(config.pinyin_correction_apply_directive);
        assert_eq!(config.asr_language, AsrLanguage::Chinese);
        assert_eq!(config.service_mode, ServiceMode::Internal);
        assert_eq!(config.service_selected_model, "");
        assert_eq!(config.service_selected_device, "");
        assert_eq!(config.service_server_path, "");
        assert_eq!(config.service_port, 6006);
        assert_eq!(config.service_threads, 0);
        assert_eq!(config.service_provider, ServiceProvider::Cpu);
        assert_eq!(config.indicator_accent, IndicatorAccent::SignalRed);
        assert_eq!(config.indicator_opacity, INDICATOR_OPACITY_DEFAULT);
        assert_eq!(config.indicator_shape, IndicatorShape::Pill);
        assert_eq!(config.indicator_theme, IndicatorTheme::Dark);
        assert!(config.indicator_border);
        assert_eq!(config.schema_version, 0);
    }

    #[test]
    fn round_trips_through_json() {
        let config = Config {
            locale: Locale::ZhCn,
            auto_start: true,
            remember_window: true,
            auto_check_update: true,
            tray_enabled: false,
            show_recording_indicator: false,
            indicator_position: IndicatorPosition::Top,
            indicator_margin: 120,
            indicator_accent: IndicatorAccent::Violet,
            indicator_opacity: 82,
            indicator_shape: IndicatorShape::Rounded,
            indicator_theme: IndicatorTheme::System,
            indicator_border: false,
            close_behavior: CloseBehavior::MinimizeToTray,
            shortcut_quick_open: String::from("Ctrl+Shift+O"),
            shortcut_voice: String::from("Ctrl+Alt+V"),
            shortcut_quick_lexicon: String::from("Ctrl+Alt+Q"),
            shortcut_directive: String::from("Ctrl+Alt+D"),
            quick_lexicon_group: String::from("g-work"),
            show_quick_lexicon_notice: true,
            quick_lexicon_notice_duration_ms: 2500,
            show_directive_notice: false,
            shortcut_output: ShortcutOutput::Paste,
            shortcut_paste_restore: true,
            shortcut_paste_shortcut: PasteShortcut::CtrlShiftV,
            custom_model_dirs: HashMap::from([(
                String::from("sense-voice-int8"),
                String::from("/models/custom"),
            )]),
            active_lexicon_groups: vec![String::from("work"), String::from("dialect")],
            strip_trailing_punct: String::from("，。！"),
            number_conversion: NumberConversion::ChineseUpper,
            pinyin_correction_enabled: true,
            pinyin_correction_rules: vec![String::from("z_zh"), String::from("n_l")],
            pinyin_correction_apply_recognition: true,
            pinyin_correction_apply_directive: false,
            asr_language: AsrLanguage::Auto,
            service_mode: ServiceMode::External,
            service_selected_model: String::from("sense-voice-int8"),
            service_selected_device: String::from("default"),
            service_server_path: String::from("/opt/sherpa-onnx/bin/server"),
            service_port: 7006,
            service_threads: 4,
            service_provider: ServiceProvider::Cuda,
            schema_version: CURRENT_SCHEMA_VERSION,
        };
        let raw = serde_json::to_value(&config).expect("config serializes");
        // 拆出两个新增键再插入：单条 json! 字面量过长会触发宏递归上限
        let mut expected = json!({ "locale": "zh-CN", "auto_start": true, "remember_window": true, "auto_check_update": true, "tray_enabled": false, "show_recording_indicator": false, "indicator_position": "top", "indicator_margin": 120, "indicator_accent": "violet", "indicator_opacity": 82, "indicator_shape": "rounded", "indicator_theme": "system", "indicator_border": false, "close_behavior": "minimize_to_tray", "shortcut_quick_open": "Ctrl+Shift+O", "shortcut_voice": "Ctrl+Alt+V", "shortcut_quick_lexicon": "Ctrl+Alt+Q", "shortcut_directive": "Ctrl+Alt+D", "quick_lexicon_group": "g-work", "show_quick_lexicon_notice": true, "quick_lexicon_notice_duration_ms": 2500, "show_directive_notice": false, "shortcut_output": "paste", "shortcut_paste_restore": true, "shortcut_paste_shortcut": "ctrl_shift_v", "custom_model_dirs": { "sense-voice-int8": "/models/custom" }, "active_lexicon_groups": ["work", "dialect"], "strip_trailing_punct": "，。！", "number_conversion": "chinese_upper", "pinyin_correction_enabled": true, "pinyin_correction_rules": ["z_zh", "n_l"], "pinyin_correction_apply_recognition": true, "pinyin_correction_apply_directive": false, "asr_language": "auto", "service_mode": "external", "service_server_path": "/opt/sherpa-onnx/bin/server", "service_port": 7006, "service_threads": 4, "service_provider": "cuda", "schema_version": 1 });
        expected["service_selected_model"] = json!("sense-voice-int8");
        expected["service_selected_device"] = json!("default");
        assert_eq!(raw, expected);
        let back: Config = serde_json::from_value(raw).expect("config deserializes");
        assert_eq!(back, config);
    }

    #[test]
    fn punct_set_normalizes_whitespace_and_duplicates() {
        assert_eq!(normalize_punct_set("，。！"), "，。！");
        assert_eq!(normalize_punct_set("，。 ，。、！"), "，。、！");
        assert_eq!(normalize_punct_set("  "), "");
        assert_eq!(normalize_punct_set("。。。。"), "。");
    }

    #[test]
    fn tolerates_missing_or_invalid_strip_trailing_punct() {
        for (raw, expected) in [
            (json!({}), ""),
            (json!({ "strip_trailing_punct": "，。！" }), "，。！"),
            (json!({ "strip_trailing_punct": 5 }), ""),
            (json!({ "strip_trailing_punct": null }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.strip_trailing_punct, expected);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_pinyin_correction() {
        // 缺键回落：关闭 + 空规则 + 两处默认开启
        let config: Config = serde_json::from_value(json!({})).expect("never fails");
        assert!(!config.pinyin_correction_enabled);
        assert_eq!(config.pinyin_correction_rules.len(), 0);
        assert!(config.pinyin_correction_apply_recognition);
        assert!(config.pinyin_correction_apply_directive);
        // 脏值回落：开关非布尔关，规则只留已知去重保序，范围非布尔开
        let config: Config = serde_json::from_value(json!({
            "pinyin_correction_enabled": "yes",
            "pinyin_correction_rules": ["z_zh", "nope", " z_zh ", "", 5, "n_l"],
            "pinyin_correction_apply_recognition": 0,
            "pinyin_correction_apply_directive": "no",
        }))
        .expect("never fails");
        assert!(!config.pinyin_correction_enabled);
        assert_eq!(config.pinyin_correction_rules, vec!["z_zh", "n_l"]);
        assert!(config.pinyin_correction_apply_recognition);
        assert!(config.pinyin_correction_apply_directive);
    }

    #[test]
    fn tolerates_missing_or_unrecognized_locale() {
        for raw in [
            json!({}),
            json!({ "locale": "fr" }),
            json!({ "locale": 5 }),
            json!({ "locale": null }),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.locale, Locale::En);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_auto_start() {
        for (raw, expected) in [
            (json!({}), false),
            (json!({ "auto_start": true }), true),
            (json!({ "auto_start": "yes" }), false),
            (json!({ "auto_start": 1 }), false),
            (json!({ "auto_start": null }), false),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.auto_start, expected);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_remember_window() {
        for (raw, expected) in [
            (json!({}), false),
            (json!({ "remember_window": true }), true),
            (json!({ "remember_window": "yes" }), false),
            (json!({ "remember_window": 1 }), false),
            (json!({ "remember_window": null }), false),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.remember_window, expected);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_auto_check_update() {
        for (raw, expected) in [
            (json!({}), false),
            (json!({ "auto_check_update": true }), true),
            (json!({ "auto_check_update": "yes" }), false),
            (json!({ "auto_check_update": 1 }), false),
            (json!({ "auto_check_update": null }), false),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.auto_check_update, expected);
        }
    }

    #[test]
    fn tray_enabled_defaults_to_on_and_tolerates_dirt() {
        for (raw, expected) in [
            (json!({}), true),
            (json!({ "tray_enabled": true }), true),
            (json!({ "tray_enabled": false }), false),
            (json!({ "tray_enabled": "yes" }), true),
            (json!({ "tray_enabled": 1 }), true),
            (json!({ "tray_enabled": null }), true),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.tray_enabled, expected);
        }
    }

    #[test]
    fn show_recording_indicator_defaults_to_on_and_tolerates_dirt() {
        for (raw, expected) in [
            (json!({}), true),
            (json!({ "show_recording_indicator": true }), true),
            (json!({ "show_recording_indicator": false }), false),
            (json!({ "show_recording_indicator": "yes" }), true),
            (json!({ "show_recording_indicator": 1 }), true),
            (json!({ "show_recording_indicator": null }), true),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.show_recording_indicator, expected);
        }
    }

    #[test]
    fn runtime_cache_roundtrips_show_recording_indicator() {
        set_show_recording_indicator_cached(false);
        assert!(!show_recording_indicator_cached());
        set_show_recording_indicator_cached(true);
        assert!(show_recording_indicator_cached());
    }

    #[test]
    fn patch_parses_show_recording_indicator_flag() {
        let absent: ConfigPatch = serde_json::from_value(json!({})).expect("empty tolerated");
        assert_eq!(absent.show_recording_indicator, None);

        let indicated: ConfigPatch =
            serde_json::from_value(json!({ "show_recording_indicator": false }))
                .expect("flag parsed");
        assert_eq!(indicated.show_recording_indicator, Some(false));
    }

    #[test]
    fn show_quick_lexicon_notice_defaults_to_on_and_tolerates_dirt() {
        for (raw, expected) in [
            (json!({}), true),
            (json!({ "show_quick_lexicon_notice": true }), true),
            (json!({ "show_quick_lexicon_notice": false }), false),
            (json!({ "show_quick_lexicon_notice": "yes" }), true),
            (json!({ "show_quick_lexicon_notice": 1 }), true),
            (json!({ "show_quick_lexicon_notice": null }), true),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.show_quick_lexicon_notice, expected);
        }
    }

    #[test]
    fn runtime_cache_roundtrips_show_quick_lexicon_notice() {
        set_show_quick_lexicon_notice_cached(false);
        assert!(!show_quick_lexicon_notice_cached());
        set_show_quick_lexicon_notice_cached(true);
        assert!(show_quick_lexicon_notice_cached());
    }

    #[test]
    fn patch_parses_show_quick_lexicon_notice_flag() {
        let absent: ConfigPatch = serde_json::from_value(json!({})).expect("empty tolerated");
        assert_eq!(absent.show_quick_lexicon_notice, None);

        let indicated: ConfigPatch =
            serde_json::from_value(json!({ "show_quick_lexicon_notice": false }))
                .expect("flag parsed");
        assert_eq!(indicated.show_quick_lexicon_notice, Some(false));
    }

    #[test]
    fn show_directive_notice_defaults_to_on_and_tolerates_dirt() {
        for (raw, expected) in [
            (json!({}), true),
            (json!({ "show_directive_notice": true }), true),
            (json!({ "show_directive_notice": false }), false),
            (json!({ "show_directive_notice": "yes" }), true),
            (json!({ "show_directive_notice": 1 }), true),
            (json!({ "show_directive_notice": null }), true),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.show_directive_notice, expected);
        }
    }

    #[test]
    fn runtime_cache_roundtrips_show_directive_notice() {
        set_show_directive_notice_cached(false);
        assert!(!show_directive_notice_cached());
        set_show_directive_notice_cached(true);
        assert!(show_directive_notice_cached());
    }

    #[test]
    fn patch_parses_show_directive_notice_flag() {
        let absent: ConfigPatch = serde_json::from_value(json!({})).expect("empty tolerated");
        assert_eq!(absent.show_directive_notice, None);

        let indicated: ConfigPatch =
            serde_json::from_value(json!({ "show_directive_notice": false })).expect("flag parsed");
        assert_eq!(indicated.show_directive_notice, Some(false));
    }

    #[test]
    fn quick_lexicon_notice_duration_defaults_and_normalizes() {
        for (raw, expected) in [
            (json!({}), 2000),
            (json!({ "quick_lexicon_notice_duration_ms": 2500 }), 2500),
            (json!({ "quick_lexicon_notice_duration_ms": 500 }), 1000),
            (json!({ "quick_lexicon_notice_duration_ms": 3500 }), 3000),
            (json!({ "quick_lexicon_notice_duration_ms": 1200 }), 1000),
            (json!({ "quick_lexicon_notice_duration_ms": 1300 }), 1500),
            (json!({ "quick_lexicon_notice_duration_ms": "2s" }), 2000),
            (json!({ "quick_lexicon_notice_duration_ms": null }), 2000),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.quick_lexicon_notice_duration_ms, expected);
        }
    }

    #[test]
    fn runtime_cache_roundtrips_quick_lexicon_notice_duration() {
        set_quick_lexicon_notice_duration_ms_cached(1500);
        assert_eq!(quick_lexicon_notice_duration_ms_cached(), 1500);
        set_quick_lexicon_notice_duration_ms_cached(9999);
        assert_eq!(quick_lexicon_notice_duration_ms_cached(), 3000);
        set_quick_lexicon_notice_duration_ms_cached(1200);
        assert_eq!(quick_lexicon_notice_duration_ms_cached(), 1000);
        set_quick_lexicon_notice_duration_ms_cached(QUICK_LEXICON_NOTICE_MS_DEFAULT);
        assert_eq!(quick_lexicon_notice_duration_ms_cached(), 2000);
    }

    #[test]
    fn patch_parses_and_normalizes_quick_lexicon_notice_duration() {
        let absent: ConfigPatch = serde_json::from_value(json!({})).expect("empty tolerated");
        assert_eq!(absent.quick_lexicon_notice_duration_ms, None);

        let indicated: ConfigPatch =
            serde_json::from_value(json!({ "quick_lexicon_notice_duration_ms": 2400 }))
                .expect("duration parsed");
        assert_eq!(indicated.quick_lexicon_notice_duration_ms, Some(2400));
        assert_eq!(
            write_entries(&indicated),
            vec![
                (KEY_QUICK_LEXICON_NOTICE_DURATION_MS, json!(2500)),
                (KEY_SCHEMA_VERSION, json!(CURRENT_SCHEMA_VERSION)),
            ]
        );
    }

    #[test]
    fn indicator_position_defaults_to_bottom_and_tolerates_dirt() {
        assert_eq!(IndicatorPosition::parse("top"), IndicatorPosition::Top);
        assert_eq!(
            IndicatorPosition::parse("  bottom  "),
            IndicatorPosition::Bottom
        );
        assert_eq!(IndicatorPosition::parse("left"), IndicatorPosition::Bottom);
        for (raw, expected) in [
            (json!({}), IndicatorPosition::Bottom),
            (
                json!({ "indicator_position": "top" }),
                IndicatorPosition::Top,
            ),
            (
                json!({ "indicator_position": "bottom" }),
                IndicatorPosition::Bottom,
            ),
            (
                json!({ "indicator_position": "side" }),
                IndicatorPosition::Bottom,
            ),
            (
                json!({ "indicator_position": 5 }),
                IndicatorPosition::Bottom,
            ),
            (
                json!({ "indicator_position": null }),
                IndicatorPosition::Bottom,
            ),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.indicator_position, expected);
        }
    }

    #[test]
    fn indicator_margin_defaults_clamps_and_tolerates_dirt() {
        for (raw, expected) in [
            (json!({}), INDICATOR_MARGIN_DEFAULT),
            (json!({ "indicator_margin": 0 }), INDICATOR_MARGIN_MIN),
            (json!({ "indicator_margin": 5 }), 5),
            (json!({ "indicator_margin": 16 }), 16),
            (json!({ "indicator_margin": 120 }), 120),
            (json!({ "indicator_margin": 256 }), 256),
            (json!({ "indicator_margin": 999 }), INDICATOR_MARGIN_MAX),
            (
                json!({ "indicator_margin": "80" }),
                INDICATOR_MARGIN_DEFAULT,
            ),
            (json!({ "indicator_margin": -10 }), INDICATOR_MARGIN_DEFAULT),
            (
                json!({ "indicator_margin": null }),
                INDICATOR_MARGIN_DEFAULT,
            ),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.indicator_margin, expected);
        }
    }

    #[test]
    fn indicator_accent_defaults_to_signal_red_and_tolerates_dirt() {
        for accent in [
            IndicatorAccent::SignalRed,
            IndicatorAccent::Amber,
            IndicatorAccent::Sky,
            IndicatorAccent::Emerald,
            IndicatorAccent::Violet,
        ] {
            assert_eq!(IndicatorAccent::parse(accent.as_str()), accent);
        }
        for (raw, expected) in [
            (json!({}), IndicatorAccent::SignalRed),
            (
                json!({ "indicator_accent": "amber" }),
                IndicatorAccent::Amber,
            ),
            (json!({ "indicator_accent": "sky" }), IndicatorAccent::Sky),
            (
                json!({ "indicator_accent": "emerald" }),
                IndicatorAccent::Emerald,
            ),
            (
                json!({ "indicator_accent": "violet" }),
                IndicatorAccent::Violet,
            ),
            (
                json!({ "indicator_accent": "  violet  " }),
                IndicatorAccent::Violet,
            ),
            (
                json!({ "indicator_accent": "magenta" }),
                IndicatorAccent::SignalRed,
            ),
            (json!({ "indicator_accent": 5 }), IndicatorAccent::SignalRed),
            (
                json!({ "indicator_accent": null }),
                IndicatorAccent::SignalRed,
            ),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.indicator_accent, expected);
        }
    }

    #[test]
    fn indicator_opacity_defaults_clamps_and_tolerates_dirt() {
        for (raw, expected) in [
            (json!({}), INDICATOR_OPACITY_DEFAULT),
            (json!({ "indicator_opacity": 0 }), INDICATOR_OPACITY_MIN),
            (json!({ "indicator_opacity": 24 }), INDICATOR_OPACITY_MIN),
            (json!({ "indicator_opacity": 25 }), 25),
            (json!({ "indicator_opacity": 70 }), 70),
            (json!({ "indicator_opacity": 80 }), 80),
            (json!({ "indicator_opacity": 100 }), 100),
            (json!({ "indicator_opacity": 101 }), INDICATOR_OPACITY_MAX),
            (json!({ "indicator_opacity": 999 }), INDICATOR_OPACITY_MAX),
            (
                json!({ "indicator_opacity": "80" }),
                INDICATOR_OPACITY_DEFAULT,
            ),
            (
                json!({ "indicator_opacity": -10 }),
                INDICATOR_OPACITY_DEFAULT,
            ),
            (
                json!({ "indicator_opacity": null }),
                INDICATOR_OPACITY_DEFAULT,
            ),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.indicator_opacity, expected);
        }
    }

    #[test]
    fn indicator_shape_defaults_to_pill_and_tolerates_dirt() {
        for shape in [
            IndicatorShape::Pill,
            IndicatorShape::Rounded,
            IndicatorShape::Square,
        ] {
            assert_eq!(IndicatorShape::parse(shape.as_str()), shape);
        }
        for (raw, expected) in [
            (json!({}), IndicatorShape::Pill),
            (json!({ "indicator_shape": "pill" }), IndicatorShape::Pill),
            (
                json!({ "indicator_shape": "rounded" }),
                IndicatorShape::Rounded,
            ),
            (
                json!({ "indicator_shape": "square" }),
                IndicatorShape::Square,
            ),
            (
                json!({ "indicator_shape": "  square  " }),
                IndicatorShape::Square,
            ),
            (json!({ "indicator_shape": "circle" }), IndicatorShape::Pill),
            (json!({ "indicator_shape": 5 }), IndicatorShape::Pill),
            (json!({ "indicator_shape": null }), IndicatorShape::Pill),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.indicator_shape, expected);
        }
    }

    #[test]
    fn indicator_theme_defaults_to_dark_and_tolerates_dirt() {
        for theme in [
            IndicatorTheme::Dark,
            IndicatorTheme::Light,
            IndicatorTheme::System,
        ] {
            assert_eq!(IndicatorTheme::parse(theme.as_str()), theme);
        }
        for (raw, expected) in [
            (json!({}), IndicatorTheme::Dark),
            (json!({ "indicator_theme": "dark" }), IndicatorTheme::Dark),
            (json!({ "indicator_theme": "light" }), IndicatorTheme::Light),
            (
                json!({ "indicator_theme": "system" }),
                IndicatorTheme::System,
            ),
            (
                json!({ "indicator_theme": "  system  " }),
                IndicatorTheme::System,
            ),
            (json!({ "indicator_theme": "auto" }), IndicatorTheme::Dark),
            (json!({ "indicator_theme": 5 }), IndicatorTheme::Dark),
            (json!({ "indicator_theme": null }), IndicatorTheme::Dark),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.indicator_theme, expected);
        }
    }

    #[test]
    fn indicator_border_defaults_to_on_and_tolerates_dirt() {
        for (raw, expected) in [
            (json!({}), true),
            (json!({ "indicator_border": true }), true),
            (json!({ "indicator_border": false }), false),
            (json!({ "indicator_border": "no" }), true),
            (json!({ "indicator_border": 0 }), true),
            (json!({ "indicator_border": null }), true),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.indicator_border, expected);
        }
    }

    #[test]
    fn indicator_runtime_caches_roundtrip_and_clamp() {
        set_indicator_position_cached(IndicatorPosition::Top);
        assert_eq!(indicator_position_cached(), IndicatorPosition::Top);
        set_indicator_position_cached(IndicatorPosition::Bottom);
        assert_eq!(indicator_position_cached(), IndicatorPosition::Bottom);

        set_indicator_margin_cached(120);
        assert_eq!(indicator_margin_cached(), 120);
        set_indicator_margin_cached(0);
        assert_eq!(indicator_margin_cached(), INDICATOR_MARGIN_MIN);
        set_indicator_margin_cached(u16::MAX);
        assert_eq!(indicator_margin_cached(), INDICATOR_MARGIN_MAX);
        set_indicator_margin_cached(INDICATOR_MARGIN_DEFAULT);
        assert_eq!(indicator_margin_cached(), INDICATOR_MARGIN_DEFAULT);

        for accent in [
            IndicatorAccent::Amber,
            IndicatorAccent::Sky,
            IndicatorAccent::Emerald,
            IndicatorAccent::Violet,
            IndicatorAccent::SignalRed,
        ] {
            set_indicator_accent_cached(accent);
            assert_eq!(indicator_accent_cached(), accent);
        }

        set_indicator_opacity_cached(80);
        assert_eq!(indicator_opacity_cached(), 80);
        set_indicator_opacity_cached(0);
        assert_eq!(indicator_opacity_cached(), INDICATOR_OPACITY_MIN);
        set_indicator_opacity_cached(u8::MAX);
        assert_eq!(indicator_opacity_cached(), INDICATOR_OPACITY_MAX);
        set_indicator_opacity_cached(INDICATOR_OPACITY_DEFAULT);
        assert_eq!(indicator_opacity_cached(), INDICATOR_OPACITY_DEFAULT);

        for shape in [
            IndicatorShape::Rounded,
            IndicatorShape::Square,
            IndicatorShape::Pill,
        ] {
            set_indicator_shape_cached(shape);
            assert_eq!(indicator_shape_cached(), shape);
        }

        for theme in [
            IndicatorTheme::Light,
            IndicatorTheme::System,
            IndicatorTheme::Dark,
        ] {
            set_indicator_theme_cached(theme);
            assert_eq!(indicator_theme_cached(), theme);
        }

        set_indicator_border_cached(false);
        assert!(!indicator_border_cached());
        set_indicator_border_cached(true);
        assert!(indicator_border_cached());
    }

    #[test]
    fn patch_parses_indicator_position_and_margin() {
        let absent: ConfigPatch = serde_json::from_value(json!({})).expect("empty tolerated");
        assert_eq!(absent.indicator_position, None);
        assert_eq!(absent.indicator_margin, None);
        assert_eq!(absent.indicator_accent, None);
        assert_eq!(absent.indicator_opacity, None);
        assert_eq!(absent.indicator_shape, None);
        assert_eq!(absent.indicator_theme, None);
        assert_eq!(absent.indicator_border, None);

        let parsed: ConfigPatch = serde_json::from_value(json!({
            "indicator_position": "top",
            "indicator_margin": 140,
            "indicator_accent": "emerald",
            "indicator_opacity": 82,
            "indicator_shape": "rounded",
            "indicator_theme": "system",
            "indicator_border": false,
        }))
        .expect("indicator settings parsed");
        assert_eq!(parsed.indicator_position, Some(IndicatorPosition::Top));
        assert_eq!(parsed.indicator_margin, Some(140));
        assert_eq!(parsed.indicator_accent, Some(IndicatorAccent::Emerald));
        assert_eq!(parsed.indicator_opacity, Some(82));
        assert_eq!(parsed.indicator_shape, Some(IndicatorShape::Rounded));
        assert_eq!(parsed.indicator_theme, Some(IndicatorTheme::System));
        assert_eq!(parsed.indicator_border, Some(false));
    }

    #[test]
    fn close_behavior_falls_back_to_prompt() {
        for (raw, expected) in [
            (json!({}), CloseBehavior::Prompt),
            (json!({ "close_behavior": "prompt" }), CloseBehavior::Prompt),
            (json!({ "close_behavior": "exit" }), CloseBehavior::Exit),
            (
                json!({ "close_behavior": "minimize_to_tray" }),
                CloseBehavior::MinimizeToTray,
            ),
            (json!({ "close_behavior": "quit" }), CloseBehavior::Prompt),
            (json!({ "close_behavior": 5 }), CloseBehavior::Prompt),
            (json!({ "close_behavior": null }), CloseBehavior::Prompt),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.close_behavior, expected);
        }
    }

    #[test]
    fn close_behavior_round_trips_through_as_str() {
        for behavior in [
            CloseBehavior::Prompt,
            CloseBehavior::Exit,
            CloseBehavior::MinimizeToTray,
        ] {
            assert_eq!(CloseBehavior::parse(behavior.as_str()), behavior);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_shortcut_quick_open() {
        for (raw, expected) in [
            (json!({}), ""),
            (
                json!({ "shortcut_quick_open": "Ctrl+Shift+O" }),
                "Ctrl+Shift+O",
            ),
            (
                json!({ "shortcut_quick_open": "  Ctrl+Shift+O  " }),
                "Ctrl+Shift+O",
            ),
            (json!({ "shortcut_quick_open": "" }), ""),
            (json!({ "shortcut_quick_open": 5 }), ""),
            (json!({ "shortcut_quick_open": null }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.shortcut_quick_open, expected);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_shortcut_voice() {
        for (raw, expected) in [
            (json!({}), ""),
            (json!({ "shortcut_voice": "Ctrl+Alt+V" }), "Ctrl+Alt+V"),
            (json!({ "shortcut_voice": "  Ctrl+Alt+V  " }), "Ctrl+Alt+V"),
            (json!({ "shortcut_voice": "" }), ""),
            (json!({ "shortcut_voice": 5 }), ""),
            (json!({ "shortcut_voice": null }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.shortcut_voice, expected);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_shortcut_quick_lexicon() {
        for (raw, expected) in [
            (json!({}), ""),
            (
                json!({ "shortcut_quick_lexicon": "Ctrl+Alt+Q" }),
                "Ctrl+Alt+Q",
            ),
            (
                json!({ "shortcut_quick_lexicon": "  Ctrl+Alt+Q  " }),
                "Ctrl+Alt+Q",
            ),
            (json!({ "shortcut_quick_lexicon": "" }), ""),
            (json!({ "shortcut_quick_lexicon": 5 }), ""),
            (json!({ "shortcut_quick_lexicon": null }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.shortcut_quick_lexicon, expected);
        }
    }

    #[test]
    fn tolerates_missing_or_invalid_shortcut_directive() {
        for (raw, expected) in [
            (json!({}), ""),
            (json!({ "shortcut_directive": "Ctrl+Alt+D" }), "Ctrl+Alt+D"),
            (
                json!({ "shortcut_directive": "  Ctrl+Alt+D  " }),
                "Ctrl+Alt+D",
            ),
            (json!({ "shortcut_directive": "" }), ""),
            (json!({ "shortcut_directive": 5 }), ""),
            (json!({ "shortcut_directive": null }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.shortcut_directive, expected);
        }
    }

    #[test]
    fn quick_lexicon_group_falls_back_to_global() {
        for (raw, expected) in [
            (json!({}), "global"),
            (json!({ "quick_lexicon_group": "g-work" }), "g-work"),
            (json!({ "quick_lexicon_group": "  g-work  " }), "g-work"),
            (json!({ "quick_lexicon_group": "" }), "global"),
            (json!({ "quick_lexicon_group": "   " }), "global"),
            (json!({ "quick_lexicon_group": 5 }), "global"),
            (json!({ "quick_lexicon_group": null }), "global"),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.quick_lexicon_group, expected);
        }
    }

    #[test]
    fn shortcut_output_fallback_rules() {
        // 缺键走新默认（粘贴），脏值一律回落剪贴板（永不触发注入）
        for (raw, expected) in [
            (json!({}), ShortcutOutput::Paste),
            (json!({ "shortcut_output": "ime" }), ShortcutOutput::Ime),
            (
                json!({ "shortcut_output": "clipboard" }),
                ShortcutOutput::Clipboard,
            ),
            (json!({ "shortcut_output": "paste" }), ShortcutOutput::Paste),
            (
                json!({ "shortcut_output": "carrier-pigeon" }),
                ShortcutOutput::Clipboard,
            ),
            (json!({ "shortcut_output": 5 }), ShortcutOutput::Clipboard),
            (
                json!({ "shortcut_output": null }),
                ShortcutOutput::Clipboard,
            ),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.shortcut_output, expected);
        }
    }

    #[test]
    fn shortcut_paste_restore_fallback_rules() {
        // 缺键与脏值一律回落 `false`（保持覆盖），只有显式 `true` 才恢复
        for (raw, expected) in [
            (json!({}), false),
            (json!({ "shortcut_paste_restore": true }), true),
            (json!({ "shortcut_paste_restore": false }), false),
            (json!({ "shortcut_paste_restore": "yes" }), false),
            (json!({ "shortcut_paste_restore": 1 }), false),
            (json!({ "shortcut_paste_restore": null }), false),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.shortcut_paste_restore, expected);
        }
    }

    #[test]
    fn custom_model_dirs_fallback_rules() {
        // 缺键、非对象一律回落空映射；空串与非字符串条目逐项丢弃
        let empty: Config = serde_json::from_value(json!({})).expect("never fails");
        assert!(empty.custom_model_dirs.is_empty());
        for raw in [
            json!({ "custom_model_dirs": 5 }),
            json!({ "custom_model_dirs": null }),
            json!({ "custom_model_dirs": "x" }),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert!(config.custom_model_dirs.is_empty());
        }
        let config: Config = serde_json::from_value(json!({
            "custom_model_dirs": {
                "sense-voice-int8": " /models/a ",
                "qwen3-1.7b-int8": "",
                "dirty": 5
            }
        }))
        .expect("never fails");
        // trim 后空串与非字符串条目逐项丢弃，其余原样保留
        assert_eq!(
            config
                .custom_model_dirs
                .get("sense-voice-int8")
                .map(String::as_str),
            Some("/models/a")
        );
        assert!(!config.custom_model_dirs.contains_key("qwen3-1.7b-int8"));
        assert!(!config.custom_model_dirs.contains_key("dirty"));
    }

    #[test]
    fn active_lexicon_groups_fallback_rules() {
        for (raw, expected) in [
            (json!({}), Vec::new()),
            (
                json!({ "active_lexicon_groups": ["work", "dialect"] }),
                vec!["work", "dialect"],
            ),
            (
                json!({ "active_lexicon_groups": ["  work  ", "", 5, null] }),
                vec!["work"],
            ),
            (json!({ "active_lexicon_groups": "work" }), Vec::new()),
            (json!({ "active_lexicon_groups": 5 }), Vec::new()),
            (json!({ "active_lexicon_groups": null }), Vec::new()),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(
                config.active_lexicon_groups,
                expected.into_iter().map(String::from).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn shortcut_output_round_trips_through_as_str() {
        for output in [
            ShortcutOutput::Ime,
            ShortcutOutput::Clipboard,
            ShortcutOutput::Paste,
        ] {
            assert_eq!(ShortcutOutput::parse(output.as_str()), output);
        }
    }

    #[test]
    fn paste_shortcut_fallback_rules() {
        // 缺键与脏值一律回落默认（`Ctrl+V`）
        for (raw, expected) in [
            (json!({}), PasteShortcut::CtrlV),
            (
                json!({ "shortcut_paste_shortcut": "ctrl_v" }),
                PasteShortcut::CtrlV,
            ),
            (
                json!({ "shortcut_paste_shortcut": "ctrl_shift_v" }),
                PasteShortcut::CtrlShiftV,
            ),
            (
                json!({ "shortcut_paste_shortcut": "ctrl_alt_v" }),
                PasteShortcut::CtrlV,
            ),
            (
                json!({ "shortcut_paste_shortcut": 5 }),
                PasteShortcut::CtrlV,
            ),
            (
                json!({ "shortcut_paste_shortcut": null }),
                PasteShortcut::CtrlV,
            ),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.shortcut_paste_shortcut, expected);
        }
    }

    #[test]
    fn paste_shortcut_round_trips_through_as_str() {
        for shortcut in [PasteShortcut::CtrlV, PasteShortcut::CtrlShiftV] {
            assert_eq!(PasteShortcut::parse(shortcut.as_str()), shortcut);
        }
    }

    #[test]
    fn tolerates_missing_or_unrecognized_schema_version() {
        for (raw, expected) in [
            (json!({}), 0_u32),
            (json!({ "schema_version": 1 }), 1),
            (json!({ "schema_version": "x" }), 0),
            (json!({ "schema_version": -1 }), 0),
            (json!({ "schema_version": null }), 0),
            (json!({ "schema_version": 5_000_000_000_u64 }), 0),
        ] {
            let config: Config = serde_json::from_value(raw).expect("never fails");
            assert_eq!(config.schema_version, expected);
        }
    }

    #[test]
    fn ignores_unknown_keys() {
        let config: Config = serde_json::from_value(json!({ "locale": "en", "theme": "dark" }))
            .expect("unknown keys ignored");
        assert_eq!(config.locale, Locale::En);
    }

    #[test]
    fn patch_treats_absent_and_null_as_no_change() {
        let absent: ConfigPatch = serde_json::from_value(json!({})).expect("patch deserializes");
        assert_eq!(absent.locale, None);
        assert_eq!(absent.auto_start, None);
        assert_eq!(absent.remember_window, None);
        assert_eq!(absent.auto_check_update, None);

        let cleared: ConfigPatch =
            serde_json::from_value(json!({ "locale": null })).expect("null tolerated");
        assert_eq!(cleared.locale, None);

        let set: ConfigPatch =
            serde_json::from_value(json!({ "locale": "zh-CN" })).expect("locale parsed");
        assert_eq!(set.locale, Some(Locale::ZhCn));

        let toggled: ConfigPatch =
            serde_json::from_value(json!({ "auto_start": true })).expect("flag parsed");
        assert_eq!(toggled.auto_start, Some(true));

        let remembered: ConfigPatch =
            serde_json::from_value(json!({ "remember_window": true })).expect("flag parsed");
        assert_eq!(remembered.remember_window, Some(true));

        let auto_checked: ConfigPatch =
            serde_json::from_value(json!({ "auto_check_update": true })).expect("flag parsed");
        assert_eq!(auto_checked.auto_check_update, Some(true));

        let trayed: ConfigPatch =
            serde_json::from_value(json!({ "tray_enabled": false })).expect("flag parsed");
        assert_eq!(trayed.tray_enabled, Some(false));

        let closed: ConfigPatch =
            serde_json::from_value(json!({ "close_behavior": "exit" })).expect("behavior parsed");
        assert_eq!(closed.close_behavior, Some(CloseBehavior::Exit));

        assert_eq!(absent.shortcut_quick_open, None);
        assert_eq!(absent.shortcut_voice, None);
        assert_eq!(absent.shortcut_quick_lexicon, None);
        assert_eq!(absent.shortcut_directive, None);
        assert_eq!(absent.quick_lexicon_group, None);
        assert_eq!(absent.shortcut_output, None);
        assert_eq!(absent.shortcut_paste_restore, None);
        assert_eq!(absent.shortcut_paste_shortcut, None);
        assert_eq!(absent.custom_model_dirs, None);
        assert_eq!(absent.active_lexicon_groups, None);

        let quick_open: ConfigPatch =
            serde_json::from_value(json!({ "shortcut_quick_open": "Ctrl+Shift+O" }))
                .expect("shortcut parsed");
        assert_eq!(
            quick_open.shortcut_quick_open,
            Some(String::from("Ctrl+Shift+O"))
        );

        let output: ConfigPatch =
            serde_json::from_value(json!({ "shortcut_output": "paste" })).expect("output parsed");
        assert_eq!(output.shortcut_output, Some(ShortcutOutput::Paste));

        let voice: ConfigPatch = serde_json::from_value(json!({ "shortcut_voice": "Ctrl+Alt+V" }))
            .expect("voice parsed");
        assert_eq!(voice.shortcut_voice, Some(String::from("Ctrl+Alt+V")));

        let quick_lexicon: ConfigPatch =
            serde_json::from_value(json!({ "shortcut_quick_lexicon": "Ctrl+Alt+Q" }))
                .expect("quick lexicon parsed");
        assert_eq!(
            quick_lexicon.shortcut_quick_lexicon,
            Some(String::from("Ctrl+Alt+Q"))
        );

        let quick_group: ConfigPatch =
            serde_json::from_value(json!({ "quick_lexicon_group": "g-work" }))
                .expect("quick group parsed");
        assert_eq!(
            quick_group.quick_lexicon_group,
            Some(String::from("g-work"))
        );

        let directive: ConfigPatch =
            serde_json::from_value(json!({ "shortcut_directive": "Ctrl+Alt+D" }))
                .expect("directive parsed");
        assert_eq!(
            directive.shortcut_directive,
            Some(String::from("Ctrl+Alt+D"))
        );

        let restore: ConfigPatch =
            serde_json::from_value(json!({ "shortcut_paste_restore": true }))
                .expect("restore parsed");
        assert_eq!(restore.shortcut_paste_restore, Some(true));

        let paste_shortcut: ConfigPatch =
            serde_json::from_value(json!({ "shortcut_paste_shortcut": "ctrl_shift_v" }))
                .expect("paste shortcut parsed");
        assert_eq!(
            paste_shortcut.shortcut_paste_shortcut,
            Some(PasteShortcut::CtrlShiftV)
        );

        let dirs: ConfigPatch = serde_json::from_value(
            json!({ "custom_model_dirs": { "sense-voice-int8": "/models/a" } }),
        )
        .expect("dirs parsed");
        assert_eq!(
            dirs.custom_model_dirs,
            Some(HashMap::from([(
                String::from("sense-voice-int8"),
                String::from("/models/a")
            )]))
        );

        let active: ConfigPatch =
            serde_json::from_value(json!({ "active_lexicon_groups": ["work", "dialect"] }))
                .expect("groups parsed");
        assert_eq!(
            active.active_lexicon_groups,
            Some(vec![String::from("work"), String::from("dialect")])
        );
    }

    #[test]
    fn patch_parses_service_keys() {
        let absent: ConfigPatch = serde_json::from_value(json!({})).expect("patch deserializes");
        assert_eq!(absent.service_mode, None);
        assert_eq!(absent.service_selected_model, None);
        assert_eq!(absent.service_selected_device, None);
        assert_eq!(absent.service_server_path, None);
        assert_eq!(absent.service_port, None);
        assert_eq!(absent.service_threads, None);
        assert_eq!(absent.service_provider, None);

        let mode: ConfigPatch =
            serde_json::from_value(json!({ "service_mode": "external" })).expect("mode parsed");
        assert_eq!(mode.service_mode, Some(ServiceMode::External));

        let selected: ConfigPatch = serde_json::from_value(json!({
            "service_selected_model": "  sense-voice-int8  ",
            "service_selected_device": "  default  "
        }))
        .expect("selected parsed");
        assert_eq!(
            selected.service_selected_model,
            Some(String::from("  sense-voice-int8  "))
        );
        assert_eq!(
            selected.service_selected_device,
            Some(String::from("  default  "))
        );

        let server_path: ConfigPatch = serde_json::from_value(
            json!({ "service_server_path": "  /opt/sherpa-onnx/bin/server  " }),
        )
        .expect("server path parsed");
        assert_eq!(
            server_path.service_server_path,
            Some(String::from("  /opt/sherpa-onnx/bin/server  "))
        );

        let port: ConfigPatch =
            serde_json::from_value(json!({ "service_port": 7006 })).expect("port parsed");
        assert_eq!(port.service_port, Some(7006));

        let threads: ConfigPatch =
            serde_json::from_value(json!({ "service_threads": 4 })).expect("threads parsed");
        assert_eq!(threads.service_threads, Some(4));

        let provider: ConfigPatch =
            serde_json::from_value(json!({ "service_provider": "cuda" })).expect("provider parsed");
        assert_eq!(provider.service_provider, Some(ServiceProvider::Cuda));
    }

    // 键级覆盖断言逐键展开，行数随配置项增长，豁免行数门禁
    #[allow(clippy::too_many_lines)]
    #[test]
    fn patch_writes_only_submitted_keys() {
        let untouched = write_entries(&ConfigPatch::default());
        assert_eq!(
            keys_of(&untouched),
            vec![KEY_SCHEMA_VERSION],
            "未提交的键不得写入"
        );

        let patched = write_entries(&ConfigPatch {
            locale: Some(Locale::ZhCn),
            auto_start: Some(true),
            remember_window: Some(true),
            auto_check_update: Some(true),
            tray_enabled: Some(false),
            show_recording_indicator: Some(false),
            indicator_position: Some(IndicatorPosition::Top),
            indicator_margin: Some(120),
            indicator_accent: Some(IndicatorAccent::Violet),
            indicator_opacity: Some(80),
            indicator_shape: Some(IndicatorShape::Square),
            indicator_theme: Some(IndicatorTheme::Light),
            indicator_border: Some(false),
            close_behavior: Some(CloseBehavior::Exit),
            shortcut_quick_open: Some(String::from("Ctrl+Shift+O")),
            shortcut_voice: Some(String::from("Ctrl+Alt+V")),
            shortcut_quick_lexicon: Some(String::from("Ctrl+Alt+Q")),
            shortcut_directive: Some(String::from("Ctrl+Alt+D")),
            quick_lexicon_group: Some(String::from("g-work")),
            show_quick_lexicon_notice: Some(false),
            quick_lexicon_notice_duration_ms: Some(1500),
            show_directive_notice: Some(false),
            shortcut_output: Some(ShortcutOutput::Ime),
            shortcut_paste_restore: Some(true),
            shortcut_paste_shortcut: Some(PasteShortcut::CtrlShiftV),
            custom_model_dirs: Some(HashMap::from([(
                String::from("sense-voice-int8"),
                String::from("/models/a"),
            )])),
            active_lexicon_groups: Some(vec![String::from("work")]),
            strip_trailing_punct: Some(String::from("，。")),
            pinyin_correction_enabled: Some(true),
            pinyin_correction_rules: Some(vec![String::from("z_zh")]),
            pinyin_correction_apply_recognition: Some(true),
            pinyin_correction_apply_directive: Some(false),
            asr_language: Some(AsrLanguage::Auto),
            number_conversion: Some(NumberConversion::Digits),
            service_mode: Some(ServiceMode::External),
            service_selected_model: Some(String::from("sense-voice-int8")),
            service_selected_device: Some(String::from("default")),
            service_server_path: Some(String::from("/opt/sherpa-onnx/bin/server")),
            service_port: Some(7006),
            service_threads: Some(4),
            service_provider: Some(ServiceProvider::Cuda),
        });
        assert_eq!(
            keys_of(&patched),
            vec![
                KEY_LOCALE,
                KEY_AUTO_START,
                KEY_REMEMBER_WINDOW,
                KEY_AUTO_CHECK_UPDATE,
                KEY_TRAY_ENABLED,
                KEY_SHOW_RECORDING_INDICATOR,
                KEY_INDICATOR_POSITION,
                KEY_INDICATOR_MARGIN,
                KEY_INDICATOR_ACCENT,
                KEY_INDICATOR_OPACITY,
                KEY_INDICATOR_SHAPE,
                KEY_INDICATOR_THEME,
                KEY_INDICATOR_BORDER,
                KEY_CLOSE_BEHAVIOR,
                KEY_SHORTCUT_QUICK_OPEN,
                KEY_SHORTCUT_OUTPUT,
                KEY_SHORTCUT_VOICE,
                KEY_SHORTCUT_QUICK_LEXICON,
                KEY_SHORTCUT_DIRECTIVE,
                KEY_QUICK_LEXICON_GROUP,
                KEY_SHOW_QUICK_LEXICON_NOTICE,
                KEY_QUICK_LEXICON_NOTICE_DURATION_MS,
                KEY_SHOW_DIRECTIVE_NOTICE,
                KEY_SHORTCUT_PASTE_RESTORE,
                KEY_SHORTCUT_PASTE_SHORTCUT,
                KEY_CUSTOM_MODEL_DIRS,
                KEY_ACTIVE_LEXICON_GROUPS,
                KEY_STRIP_TRAILING_PUNCT,
                KEY_PINYIN_CORRECTION_ENABLED,
                KEY_PINYIN_CORRECTION_RULES,
                KEY_PINYIN_CORRECTION_APPLY_RECOGNITION,
                KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE,
                KEY_ASR_LANGUAGE,
                KEY_NUMBER_CONVERSION,
                KEY_SERVICE_MODE,
                KEY_SERVICE_SELECTED_MODEL,
                KEY_SERVICE_SELECTED_DEVICE,
                KEY_SERVICE_SERVER_PATH,
                KEY_SERVICE_PORT,
                KEY_SERVICE_THREADS,
                KEY_SERVICE_PROVIDER,
                KEY_SCHEMA_VERSION
            ]
        );
        assert_eq!(patched[0].1, json!("zh-CN"));
        assert_eq!(patched[1].1, json!(true));
        assert_eq!(patched[2].1, json!(true));
        assert_eq!(patched[3].1, json!(true));
        assert_eq!(patched[4].1, json!(false));
        assert_eq!(patched[5].1, json!(false));
        assert_eq!(patched[6].1, json!("top"));
        assert_eq!(patched[7].1, json!(120));
        assert_eq!(patched[8].1, json!("violet"));
        assert_eq!(patched[9].1, json!(80));
        assert_eq!(patched[10].1, json!("square"));
        assert_eq!(patched[11].1, json!("light"));
        assert_eq!(patched[12].1, json!(false));
        assert_eq!(patched[13].1, json!("exit"));
        assert_eq!(patched[14].1, json!("Ctrl+Shift+O"));
        assert_eq!(patched[15].1, json!("ime"));
        assert_eq!(patched[16].1, json!("Ctrl+Alt+V"));
        assert_eq!(patched[17].1, json!("Ctrl+Alt+Q"));
        assert_eq!(patched[18].1, json!("Ctrl+Alt+D"));
        assert_eq!(patched[19].1, json!("g-work"));
        assert_eq!(patched[20].1, json!(false));
        assert_eq!(patched[21].1, json!(1500));
        assert_eq!(patched[22].1, json!(false));
        assert_eq!(patched[23].1, json!(true));
        assert_eq!(patched[24].1, json!("ctrl_shift_v"));
        assert_eq!(patched[25].1, json!({ "sense-voice-int8": "/models/a" }));
        assert_eq!(patched[26].1, json!(["work"]));
        assert_eq!(patched[27].1, json!("，。"));
        assert_eq!(patched[28].1, json!(true));
        assert_eq!(patched[29].1, json!(["z_zh"]));
        assert_eq!(patched[30].1, json!(true));
        assert_eq!(patched[31].1, json!(false));
        assert_eq!(patched[32].1, json!("auto"));
        assert_eq!(patched[33].1, json!("digits"));
        assert_eq!(patched[34].1, json!("external"));
        assert_eq!(patched[35].1, json!("sense-voice-int8"));
        assert_eq!(patched[36].1, json!("default"));
        assert_eq!(patched[37].1, json!("/opt/sherpa-onnx/bin/server"));
        assert_eq!(patched[38].1, json!(7006));
        assert_eq!(patched[39].1, json!(4));
        assert_eq!(patched[40].1, json!("cuda"));
    }

    #[test]
    fn number_conversion_falls_back_to_off() {
        for mode in [
            NumberConversion::Off,
            NumberConversion::Digits,
            NumberConversion::ChineseLower,
            NumberConversion::ChineseUpper,
        ] {
            assert_eq!(NumberConversion::parse(mode.as_str()), mode);
        }
        for (raw, expected) in [
            (json!({}), NumberConversion::Off),
            (
                json!({ "number_conversion": "digits" }),
                NumberConversion::Digits,
            ),
            (
                json!({ "number_conversion": "chinese_lower" }),
                NumberConversion::ChineseLower,
            ),
            (
                json!({ "number_conversion": "chinese_upper" }),
                NumberConversion::ChineseUpper,
            ),
            (
                json!({ "number_conversion": "  digits  " }),
                NumberConversion::Digits,
            ),
            (
                json!({ "number_conversion": "arabic" }),
                NumberConversion::Off,
            ),
            (json!({ "number_conversion": "" }), NumberConversion::Off),
            (json!({ "number_conversion": 5 }), NumberConversion::Off),
            (json!({ "number_conversion": null }), NumberConversion::Off),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.number_conversion, expected);
        }
    }

    #[test]
    fn asr_language_falls_back_to_chinese() {
        assert_eq!(AsrLanguage::parse("auto"), AsrLanguage::Auto);
        assert_eq!(AsrLanguage::parse("chinese"), AsrLanguage::Chinese);
        assert_eq!(AsrLanguage::parse("fr"), AsrLanguage::Chinese);
        assert_eq!(AsrLanguage::parse(""), AsrLanguage::Chinese);

        // 读取侧容错：未知标签与非字符串都回落中文，绝不让整包解析失败
        let unknown: Config =
            serde_json::from_value(json!({ "asr_language": "fr" })).expect("config parsed");
        assert_eq!(unknown.asr_language, AsrLanguage::Chinese);
        let wrong_type: Config =
            serde_json::from_value(json!({ "asr_language": 1 })).expect("config parsed");
        assert_eq!(wrong_type.asr_language, AsrLanguage::Chinese);
    }

    #[test]
    fn service_server_path_write_validation() {
        for raw in [
            "/opt/sherpa-onnx/bin/server",
            "  /opt/sherpa-onnx/bin/server  ",
            "",
            "   ",
        ] {
            let patch = ConfigPatch {
                service_server_path: Some(String::from(raw)),
                ..ConfigPatch::default()
            };
            assert!(validate_service_server_path(&patch).is_ok(), "{raw:?}");
        }
        assert!(validate_service_server_path(&ConfigPatch::default()).is_ok());
        let relative = ConfigPatch {
            service_server_path: Some(String::from("sherpa-onnx/server")),
            ..ConfigPatch::default()
        };
        let err = validate_service_server_path(&relative).expect_err("relative rejected");
        assert!(format!("{err:#}").contains("absolute"));
    }

    #[test]
    fn service_mode_round_trips_through_as_str() {
        for mode in [ServiceMode::Internal, ServiceMode::External] {
            assert_eq!(ServiceMode::parse(mode.as_str()), mode);
        }
    }

    #[test]
    fn service_provider_round_trips_through_as_str() {
        for provider in [
            ServiceProvider::Cpu,
            ServiceProvider::Cuda,
            ServiceProvider::Coreml,
        ] {
            assert_eq!(ServiceProvider::parse(provider.as_str()), provider);
        }
    }

    #[test]
    fn service_mode_falls_back_to_internal() {
        for (raw, expected) in [
            (json!({}), ServiceMode::Internal),
            (json!({ "service_mode": "internal" }), ServiceMode::Internal),
            (json!({ "service_mode": "external" }), ServiceMode::External),
            (
                json!({ "service_mode": "  external  " }),
                ServiceMode::External,
            ),
            (json!({ "service_mode": "remote" }), ServiceMode::Internal),
            (json!({ "service_mode": "" }), ServiceMode::Internal),
            (json!({ "service_mode": 5 }), ServiceMode::Internal),
            (json!({ "service_mode": null }), ServiceMode::Internal),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.service_mode, expected);
        }
    }

    #[test]
    fn service_server_path_falls_back_to_empty() {
        for (raw, expected) in [
            (json!({}), ""),
            (
                json!({ "service_server_path": "/opt/sherpa-onnx/bin/server" }),
                "/opt/sherpa-onnx/bin/server",
            ),
            (
                json!({ "service_server_path": "  /opt/sherpa-onnx/bin/server  " }),
                "/opt/sherpa-onnx/bin/server",
            ),
            (json!({ "service_server_path": "" }), ""),
            (json!({ "service_server_path": 5 }), ""),
            (json!({ "service_server_path": null }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.service_server_path, expected);
        }
    }

    #[test]
    fn service_selection_falls_back_to_empty() {
        for (raw, expected) in [
            (json!({}), ""),
            (
                json!({ "service_selected_model": "sense-voice-int8" }),
                "sense-voice-int8",
            ),
            (
                json!({ "service_selected_model": "  sense-voice-int8  " }),
                "sense-voice-int8",
            ),
            (json!({ "service_selected_model": 5 }), ""),
            (json!({ "service_selected_model": null }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.service_selected_model, expected);
        }
        for (raw, expected) in [
            (json!({}), ""),
            (json!({ "service_selected_device": "default" }), "default"),
            (
                json!({ "service_selected_device": "  USB Mic  " }),
                "USB Mic",
            ),
            (json!({ "service_selected_device": false }), ""),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.service_selected_device, expected);
        }
    }

    #[test]
    fn service_port_falls_back_to_default() {
        for (raw, expected) in [
            (json!({}), 6006_u16),
            (json!({ "service_port": 7006 }), 7006),
            (json!({ "service_port": 1 }), 1),
            (json!({ "service_port": 65535 }), 65535),
            (json!({ "service_port": 0 }), 6006),
            (json!({ "service_port": 65536 }), 6006),
            (json!({ "service_port": -1 }), 6006),
            (json!({ "service_port": "6006" }), 6006),
            (json!({ "service_port": null }), 6006),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.service_port, expected);
        }
    }

    #[test]
    fn service_threads_falls_back_to_auto() {
        for (raw, expected) in [
            (json!({}), 0_u32),
            (json!({ "service_threads": 4 }), 4),
            (json!({ "service_threads": 0 }), 0),
            (json!({ "service_threads": -1 }), 0),
            (json!({ "service_threads": "4" }), 0),
            (json!({ "service_threads": null }), 0),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.service_threads, expected);
        }
    }

    #[test]
    fn service_provider_falls_back_to_cpu() {
        for (raw, expected) in [
            (json!({}), ServiceProvider::Cpu),
            (json!({ "service_provider": "cpu" }), ServiceProvider::Cpu),
            (json!({ "service_provider": "cuda" }), ServiceProvider::Cuda),
            (
                json!({ "service_provider": "coreml" }),
                ServiceProvider::Coreml,
            ),
            (
                json!({ "service_provider": "  cuda  " }),
                ServiceProvider::Cuda,
            ),
            (json!({ "service_provider": "rocm" }), ServiceProvider::Cpu),
            (json!({ "service_provider": "" }), ServiceProvider::Cpu),
            (json!({ "service_provider": 5 }), ServiceProvider::Cpu),
            (json!({ "service_provider": null }), ServiceProvider::Cpu),
        ] {
            let config: Config = serde_json::from_value(raw).expect("config parsed");
            assert_eq!(config.service_provider, expected);
        }
    }

    #[test]
    fn reset_covers_every_known_key() {
        // 期望派生自全量补丁的写入清单：`write_entries` 加新键而 `reset_patch` 遗漏时必失败
        let full = ConfigPatch {
            locale: Some(Locale::En),
            auto_start: Some(true),
            remember_window: Some(true),
            auto_check_update: Some(true),
            tray_enabled: Some(false),
            show_recording_indicator: Some(false),
            indicator_position: Some(IndicatorPosition::Top),
            indicator_margin: Some(120),
            indicator_accent: Some(IndicatorAccent::Violet),
            indicator_opacity: Some(80),
            indicator_shape: Some(IndicatorShape::Square),
            indicator_theme: Some(IndicatorTheme::Light),
            indicator_border: Some(false),
            close_behavior: Some(CloseBehavior::Exit),
            shortcut_quick_open: Some(String::from("Ctrl+Shift+O")),
            shortcut_output: Some(ShortcutOutput::Paste),
            shortcut_voice: Some(String::from("Ctrl+Alt+V")),
            shortcut_quick_lexicon: Some(String::from("Ctrl+Alt+Q")),
            shortcut_directive: Some(String::from("Ctrl+Alt+D")),
            quick_lexicon_group: Some(String::from("g-work")),
            show_quick_lexicon_notice: Some(true),
            quick_lexicon_notice_duration_ms: Some(2500),
            show_directive_notice: Some(true),
            shortcut_paste_restore: Some(true),
            shortcut_paste_shortcut: Some(PasteShortcut::CtrlShiftV),
            custom_model_dirs: Some(HashMap::new()),
            active_lexicon_groups: Some(vec![String::from("work")]),
            strip_trailing_punct: Some(String::from("，。")),
            pinyin_correction_enabled: Some(true),
            pinyin_correction_rules: Some(vec![String::from("z_zh")]),
            pinyin_correction_apply_recognition: Some(true),
            pinyin_correction_apply_directive: Some(true),
            asr_language: Some(AsrLanguage::Auto),
            number_conversion: Some(NumberConversion::Digits),
            service_mode: Some(ServiceMode::External),
            service_selected_model: Some(String::from("sense-voice-int8")),
            service_selected_device: Some(String::from("default")),
            service_server_path: Some(String::from("/opt/sherpa-onnx/bin/server")),
            service_port: Some(7006),
            service_threads: Some(4),
            service_provider: Some(ServiceProvider::Cuda),
        };
        let entries = write_entries(&reset_patch());
        assert_eq!(
            keys_of(&entries),
            keys_of(&write_entries(&full)),
            "新增配置项时必须同步 reset_patch"
        );
        assert_eq!(entries[0].1, json!(Locale::default().as_str()));
        assert_eq!(entries[1].1, json!(false));
        assert_eq!(entries[2].1, json!(false));
        assert_eq!(entries[3].1, json!(false));
        assert_eq!(entries[4].1, json!(true));
        assert_eq!(entries[5].1, json!(default_show_recording_indicator()));
        assert_eq!(entries[6].1, json!(IndicatorPosition::default().as_str()));
        assert_eq!(entries[7].1, json!(default_indicator_margin()));
        assert_eq!(entries[8].1, json!(IndicatorAccent::default().as_str()));
        assert_eq!(entries[9].1, json!(default_indicator_opacity()));
        assert_eq!(entries[10].1, json!(IndicatorShape::default().as_str()));
        assert_eq!(entries[11].1, json!(IndicatorTheme::default().as_str()));
        assert_eq!(entries[12].1, json!(default_indicator_border()));
        assert_eq!(entries[13].1, json!(CloseBehavior::default().as_str()));
        assert_eq!(entries[14].1, json!(""));
        assert_eq!(entries[15].1, json!(ShortcutOutput::default().as_str()));
        assert_eq!(entries[16].1, json!(""));
        assert_eq!(entries[17].1, json!(""));
        assert_eq!(entries[18].1, json!(""));
        assert_eq!(entries[19].1, json!("global"));
        assert_eq!(entries[20].1, json!(default_show_quick_lexicon_notice()));
        assert_eq!(
            entries[21].1,
            json!(default_quick_lexicon_notice_duration_ms())
        );
        assert_eq!(entries[22].1, json!(default_show_directive_notice()));
        assert_eq!(entries[23].1, json!(false));
        assert_eq!(entries[24].1, json!(PasteShortcut::default().as_str()));
        assert_eq!(entries[25].1, json!({}));
        assert_eq!(entries[26].1, json!([]));
        assert_eq!(entries[27].1, json!(""));
        assert_eq!(entries[28].1, json!(false));
        assert_eq!(entries[29].1, json!([]));
        assert_eq!(entries[30].1, json!(true));
        assert_eq!(entries[31].1, json!(true));
        assert_eq!(entries[32].1, json!(AsrLanguage::default().as_str()));
        assert_eq!(entries[33].1, json!(NumberConversion::default().as_str()));
        assert_eq!(entries[34].1, json!(ServiceMode::default().as_str()));
        assert_eq!(entries[35].1, json!(""));
        assert_eq!(entries[36].1, json!(""));
        assert_eq!(entries[37].1, json!(""));
        assert_eq!(entries[38].1, json!(default_service_port()));
        assert_eq!(entries[39].1, json!(0));
        assert_eq!(entries[40].1, json!(ServiceProvider::default().as_str()));
        assert_eq!(entries[41].1, json!(CURRENT_SCHEMA_VERSION));
    }

    #[test]
    fn locale_side_effect_triggers_only_on_change() {
        let base = Config {
            locale: Locale::En,
            auto_start: false,
            remember_window: false,
            auto_check_update: false,
            tray_enabled: true,
            show_recording_indicator: default_show_recording_indicator(),
            indicator_position: default_indicator_position(),
            indicator_margin: default_indicator_margin(),
            indicator_accent: default_indicator_accent(),
            indicator_opacity: default_indicator_opacity(),
            indicator_shape: default_indicator_shape(),
            indicator_theme: default_indicator_theme(),
            indicator_border: default_indicator_border(),
            close_behavior: CloseBehavior::Prompt,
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
            schema_version: CURRENT_SCHEMA_VERSION,
        };
        assert!(!needs_locale_apply(&base, &base));

        let switched = Config {
            locale: Locale::ZhCn,
            ..Config::default()
        };
        assert!(needs_locale_apply(&base, &switched));
    }

    #[test]
    fn autostart_sync_triggers_only_on_change() {
        let off = ConfigPatch {
            auto_start: Some(false),
            ..ConfigPatch::default()
        };
        assert_eq!(wants_autostart_sync(&off, false), None);

        let on = ConfigPatch {
            auto_start: Some(true),
            ..ConfigPatch::default()
        };
        assert_eq!(wants_autostart_sync(&on, false), Some(true));
        assert_eq!(wants_autostart_sync(&on, true), None);

        // 关闭路径：当前开启时提交关闭，必须触发一次同步
        let off_while_on = ConfigPatch {
            auto_start: Some(false),
            ..ConfigPatch::default()
        };
        assert_eq!(wants_autostart_sync(&off_while_on, true), Some(false));

        assert_eq!(wants_autostart_sync(&ConfigPatch::default(), false), None);
    }

    /// 关托盘时“最小化到托盘”无处可去，补丁与存量任一侧触发都要回落弹窗提示
    fn minimized(before: &Config) -> Config {
        Config {
            close_behavior: CloseBehavior::MinimizeToTray,
            ..before.clone()
        }
    }

    #[test]
    fn disabling_tray_rolls_back_minimize_to_prompt() {
        let before = minimized(&Config::default());
        let patch = ConfigPatch {
            tray_enabled: Some(false),
            ..ConfigPatch::default()
        };

        assert_eq!(
            coerce_patch(&before, &patch).close_behavior,
            Some(CloseBehavior::Prompt)
        );
    }

    #[test]
    fn inline_disable_with_minimize_rolls_back_to_prompt() {
        let patch = ConfigPatch {
            tray_enabled: Some(false),
            close_behavior: Some(CloseBehavior::MinimizeToTray),
            ..ConfigPatch::default()
        };

        assert_eq!(
            coerce_patch(&Config::default(), &patch).close_behavior,
            Some(CloseBehavior::Prompt)
        );
    }

    #[test]
    fn tray_enabled_keeps_minimize_untouched() {
        let before = minimized(&Config::default());
        let patch = ConfigPatch {
            tray_enabled: Some(true),
            ..ConfigPatch::default()
        };

        assert_eq!(coerce_patch(&before, &patch).close_behavior, None);
    }

    #[test]
    fn coerce_patch_clamps_indicator_margin_to_valid_range() {
        let before = Config::default();
        for (raw, expected) in [
            (0, INDICATOR_MARGIN_MIN),
            (5, 5),
            (16, 16),
            (120, 120),
            (256, 256),
            (u16::MAX, INDICATOR_MARGIN_MAX),
        ] {
            let patch = ConfigPatch {
                indicator_margin: Some(raw),
                ..ConfigPatch::default()
            };
            assert_eq!(
                coerce_patch(&before, &patch).indicator_margin,
                Some(expected)
            );
        }
    }

    #[test]
    fn coerce_patch_clamps_indicator_opacity_to_valid_range() {
        let before = Config::default();
        for (raw, expected) in [
            (0, INDICATOR_OPACITY_MIN),
            (24, INDICATOR_OPACITY_MIN),
            (25, 25),
            (75, 75),
            (100, 100),
            (u8::MAX, INDICATOR_OPACITY_MAX),
        ] {
            let patch = ConfigPatch {
                indicator_opacity: Some(raw),
                ..ConfigPatch::default()
            };
            assert_eq!(
                coerce_patch(&before, &patch).indicator_opacity,
                Some(expected)
            );
        }
    }

    #[test]
    fn unrelated_patch_leaves_close_behavior_alone() {
        let before = Config::default();
        let patch = ConfigPatch {
            auto_start: Some(true),
            ..ConfigPatch::default()
        };

        assert_eq!(coerce_patch(&before, &patch), patch);
    }

    /// 把 JSON fixture 转成迁移链使用的快照
    fn snapshot(raw: &Value) -> Map<String, Value> {
        raw.as_object().cloned().expect("fixture is an object")
    }

    #[test]
    fn config_key_order_covers_all_written_keys() {
        let written = keys_of(&write_entries(&reset_patch()));
        assert_eq!(CONFIG_KEY_ORDER.len(), written.len());
        let mut expected = written;
        expected.sort_unstable();
        let mut actual = CONFIG_KEY_ORDER.to_vec();
        actual.sort_unstable();
        let mut unique = actual.clone();
        unique.dedup();
        assert_eq!(
            unique.len(),
            actual.len(),
            "CONFIG_KEY_ORDER 不得包含重复键"
        );
        assert_eq!(actual, expected, "CONFIG_KEY_ORDER 必须覆盖全部配置键");
    }

    #[test]
    fn config_serialization_uses_category_order_and_keeps_unknown_keys() {
        let mut cache = HashMap::new();
        for key in CONFIG_KEY_ORDER {
            cache.insert((*key).to_owned(), Value::Null);
        }
        cache.insert(KEY_LOCALE.to_owned(), json!("zh-CN"));
        cache.insert(KEY_SCHEMA_VERSION.to_owned(), json!(1));
        cache.insert(KEY_SERVICE_PORT.to_owned(), json!(7006));
        cache.insert("zzz_unknown".to_owned(), json!(1));
        cache.insert("aaa_unknown".to_owned(), json!(true));

        let bytes = serialize_config(&cache).expect("config serializes");
        let text = String::from_utf8(bytes.clone()).expect("serialized JSON is UTF-8");
        let mut last = 0;
        for key in CONFIG_KEY_ORDER {
            let position = text
                .find(&format!("\"{key}\""))
                .unwrap_or_else(|| panic!("missing key {key}"));
            assert!(position > last, "key order broken at {key}");
            last = position;
        }
        let first_extra = text.find("\"aaa_unknown\"").expect("first extra key");
        let second_extra = text.find("\"zzz_unknown\"").expect("second extra key");
        assert!(last < first_extra && first_extra < second_extra);

        let parsed: Value = serde_json::from_slice(&bytes).expect("valid JSON object");
        assert_eq!(parsed.get(KEY_LOCALE), Some(&json!("zh-CN")));
        assert_eq!(parsed.get(KEY_SERVICE_PORT), Some(&json!(7006)));
        assert_eq!(parsed.get("aaa_unknown"), Some(&json!(true)));
    }

    #[test]
    fn migration_chain_matches_current_version() {
        assert_eq!(
            MIGRATIONS.len(),
            CURRENT_SCHEMA_VERSION as usize,
            "每次递增 CURRENT_SCHEMA_VERSION 必须补一级迁移"
        );
    }

    #[test]
    fn migrates_legacy_snapshot_without_losing_unknown_keys() {
        let mut map = snapshot(&json!({ "locale": "zh_Hans_CN", "theme": "dark" }));

        assert!(migrate_snapshot(&mut map));

        assert_eq!(map.get(KEY_LOCALE).and_then(Value::as_str), Some("zh-CN"));
        assert_eq!(schema_version_of(&map), CURRENT_SCHEMA_VERSION);
        assert_eq!(
            map.get("theme").and_then(Value::as_str),
            Some("dark"),
            "未知键不得丢失"
        );
    }

    #[test]
    fn migrates_unrecognized_locale_to_default() {
        let mut map = snapshot(&json!({ "locale": "fr" }));

        assert!(migrate_snapshot(&mut map));

        assert_eq!(map.get(KEY_LOCALE).and_then(Value::as_str), Some("en"));
    }

    #[test]
    fn snapshot_at_current_version_needs_no_write() {
        let mut map =
            snapshot(&json!({ "locale": "en", "schema_version": CURRENT_SCHEMA_VERSION }));
        let original = map.clone();

        assert!(!migrate_snapshot(&mut map));
        assert_eq!(map, original);
    }

    #[test]
    fn snapshot_from_newer_version_is_left_untouched() {
        let mut map = snapshot(&json!({
            "locale": "en",
            "schema_version": CURRENT_SCHEMA_VERSION + 7
        }));
        let original = map.clone();

        assert!(!migrate_snapshot(&mut map), "降级运行不得回写配置");
        assert_eq!(map, original);
    }

    #[test]
    fn empty_snapshot_needs_no_write() {
        let mut map: Map<String, Value> = Map::new();

        assert!(!migrate_snapshot(&mut map), "全新安装不写入");
        assert_eq!(map, Map::new());
    }

    #[test]
    fn dirty_version_key_is_treated_as_legacy() {
        let mut map = snapshot(&json!({ "locale": "zh-CN", "schema_version": "x" }));

        assert!(migrate_snapshot(&mut map));

        assert_eq!(schema_version_of(&map), CURRENT_SCHEMA_VERSION);
    }
}

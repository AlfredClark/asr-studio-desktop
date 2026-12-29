//! 配置默认值、边界常量与归一化规则。

use super::enums::{IndicatorAccent, IndicatorPosition, IndicatorShape, IndicatorTheme};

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

/// 外部服务端口的默认值：与 `sherpa-onnx-offline-websocket-server` 的 `--port` 默认一致
pub const fn default_service_port() -> u16 {
    6006
}

/// 拼音纠正应用范围开关的默认值：启用后默认识别与指令都生效
pub const fn default_pinyin_correction_apply() -> bool {
    true
}

/// 系统托盘开关的默认值：开箱即见托盘
pub const fn default_tray_enabled() -> bool {
    true
}

/// 录制/识别悬浮指示开关的默认值：开箱即显示指示
pub const fn default_show_recording_indicator() -> bool {
    true
}

/// 录制/识别悬浮指示位置的默认值：下方
pub const fn default_indicator_position() -> IndicatorPosition {
    IndicatorPosition::Bottom
}

/// 录制/识别悬浮指示间距的默认值：64 逻辑像素
pub const fn default_indicator_margin() -> u16 {
    INDICATOR_MARGIN_DEFAULT
}

/// 录制/识别悬浮指示强调色的默认值：Signal Red
pub const fn default_indicator_accent() -> IndicatorAccent {
    IndicatorAccent::SignalRed
}

/// 录制/识别悬浮指示背景不透明度的默认值：75%
pub const fn default_indicator_opacity() -> u8 {
    INDICATOR_OPACITY_DEFAULT
}

/// 录制/识别悬浮指示圆角形态的默认值：胶囊
pub const fn default_indicator_shape() -> IndicatorShape {
    IndicatorShape::Pill
}

/// 录制/识别悬浮指示主题的默认值：深色
pub const fn default_indicator_theme() -> IndicatorTheme {
    IndicatorTheme::Dark
}

/// 录制/识别悬浮指示描边开关的默认值：开启
pub const fn default_indicator_border() -> bool {
    true
}

/// 快捷词库目标分组的默认值：全局分组（恒存在，无需校验）
pub fn default_quick_lexicon_group() -> String {
    crate::cores::lexicon::GLOBAL_GROUP_ID.to_owned()
}

/// 快捷词库收录提醒的默认值：开启
pub const fn default_show_quick_lexicon_notice() -> bool {
    true
}

/// 快捷词库收录提醒时长的默认值：2 秒
pub const fn default_quick_lexicon_notice_duration_ms() -> u16 {
    QUICK_LEXICON_NOTICE_MS_DEFAULT
}

/// 指令执行提醒的默认值：开启
pub const fn default_show_directive_notice() -> bool {
    true
}

/// 把收录提醒时长归一到合法范围并对齐到最近步长档位
pub fn normalize_quick_lexicon_notice_ms(raw: u16) -> u16 {
    let clamped = raw.clamp(QUICK_LEXICON_NOTICE_MS_MIN, QUICK_LEXICON_NOTICE_MS_MAX);
    let aligned = ((u32::from(clamped) + u32::from(QUICK_LEXICON_NOTICE_MS_STEP) / 2)
        / u32::from(QUICK_LEXICON_NOTICE_MS_STEP))
        * u32::from(QUICK_LEXICON_NOTICE_MS_STEP);
    let normalized = u16::try_from(aligned).unwrap_or(QUICK_LEXICON_NOTICE_MS_DEFAULT);
    normalized.clamp(QUICK_LEXICON_NOTICE_MS_MIN, QUICK_LEXICON_NOTICE_MS_MAX)
}

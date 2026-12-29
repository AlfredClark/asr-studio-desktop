//! 配置运行时缓存：高频读取走原子，不访问 store。

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};

use super::store::{
    load_indicator_accent, load_indicator_border, load_indicator_margin, load_indicator_opacity,
    load_indicator_position, load_indicator_shape, load_indicator_theme,
    load_quick_lexicon_notice_duration_ms, load_show_directive_notice,
    load_show_quick_lexicon_notice, load_show_recording_indicator,
};
use super::types::{
    INDICATOR_MARGIN_DEFAULT, INDICATOR_MARGIN_MAX, INDICATOR_MARGIN_MIN,
    INDICATOR_OPACITY_DEFAULT, INDICATOR_OPACITY_MAX, INDICATOR_OPACITY_MIN, IndicatorAccent,
    IndicatorPosition, IndicatorShape, IndicatorTheme, QUICK_LEXICON_NOTICE_MS_DEFAULT,
    normalize_quick_lexicon_notice_ms,
};

/// 录制指示开关的运行时缓存：worker 高频读取不查 store；`apply_runtime_effects` 同步更新
pub(super) static SHOW_RECORDING_INDICATOR_CACHE: AtomicBool = AtomicBool::new(true);
/// 快捷词库收录提醒开关的运行时缓存：浮窗 worker 与收录路径高频读取不查 store
pub(super) static SHOW_QUICK_LEXICON_NOTICE_CACHE: AtomicBool = AtomicBool::new(true);
/// 指令执行提醒开关的运行时缓存
pub(super) static SHOW_DIRECTIVE_NOTICE_CACHE: AtomicBool = AtomicBool::new(true);
/// 提醒时长运行时缓存（毫秒，已对齐合法范围与步长；收录提醒与指令提醒共用）
pub(super) static QUICK_LEXICON_NOTICE_MS_CACHE: AtomicU16 =
    AtomicU16::new(QUICK_LEXICON_NOTICE_MS_DEFAULT);
/// 悬浮指示位置运行时缓存：0 上方 / 1 下方
pub(super) static INDICATOR_POSITION_CACHE: AtomicU8 =
    AtomicU8::new(IndicatorPosition::Bottom.as_u8());
/// 悬浮指示间距运行时缓存（逻辑像素，已夹紧到合法范围）
pub(super) static INDICATOR_MARGIN_CACHE: AtomicU16 = AtomicU16::new(INDICATOR_MARGIN_DEFAULT);
/// 悬浮指示强调色运行时缓存
pub(super) static INDICATOR_ACCENT_CACHE: AtomicU8 =
    AtomicU8::new(IndicatorAccent::SignalRed.as_u8());
/// 悬浮指示背景不透明度运行时缓存（百分比，已夹紧到合法范围）
pub(super) static INDICATOR_OPACITY_CACHE: AtomicU8 = AtomicU8::new(INDICATOR_OPACITY_DEFAULT);
/// 悬浮指示圆角形态运行时缓存
pub(super) static INDICATOR_SHAPE_CACHE: AtomicU8 = AtomicU8::new(IndicatorShape::Pill.as_u8());
/// 悬浮指示主题运行时缓存
pub(super) static INDICATOR_THEME_CACHE: AtomicU8 = AtomicU8::new(IndicatorTheme::Dark.as_u8());
/// 悬浮指示描边开关运行时缓存
pub(super) static INDICATOR_BORDER_CACHE: AtomicBool = AtomicBool::new(true);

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
pub(super) fn clamp_indicator_margin(margin: u16) -> u16 {
    margin.clamp(INDICATOR_MARGIN_MIN, INDICATOR_MARGIN_MAX)
}

/// 把背景不透明度夹紧到 `INDICATOR_OPACITY_MIN..=INDICATOR_OPACITY_MAX`
pub(super) fn clamp_indicator_opacity(opacity: u8) -> u8 {
    opacity.clamp(INDICATOR_OPACITY_MIN, INDICATOR_OPACITY_MAX)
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

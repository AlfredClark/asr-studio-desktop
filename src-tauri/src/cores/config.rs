//! 配置中心门面：按键/类型/缓存/持久化/迁移/副作用拆为子模块，统一从此导出。
#![allow(unused_imports)]

mod cache;
mod effects;
mod keys;
mod migrate;
mod schema;
mod store;
mod types;

#[cfg(test)]
mod tests;

pub use cache::{
    indicator_accent_cached, indicator_border_cached, indicator_margin_cached,
    indicator_opacity_cached, indicator_position_cached, indicator_shape_cached,
    indicator_theme_cached, quick_lexicon_notice_duration_ms_cached, seed_indicator_cache,
    set_indicator_accent_cached, set_indicator_border_cached, set_indicator_margin_cached,
    set_indicator_opacity_cached, set_indicator_position_cached, set_indicator_shape_cached,
    set_indicator_theme_cached, set_quick_lexicon_notice_duration_ms_cached,
    set_show_directive_notice_cached, set_show_quick_lexicon_notice_cached,
    set_show_recording_indicator_cached, show_directive_notice_cached,
    show_quick_lexicon_notice_cached, show_recording_indicator_cached,
};
pub use effects::{reset, set_custom_model_dir, setup, update};
pub use keys::STORE_FILE;
pub use migrate::{CURRENT_SCHEMA_VERSION, migrate};
pub use store::{
    load_active_lexicon_groups, load_asr_language, load_config, load_custom_model_dirs,
    load_indicator_accent, load_indicator_border, load_indicator_margin, load_indicator_opacity,
    load_indicator_position, load_indicator_shape, load_indicator_theme, load_number_conversion,
    load_pinyin_correction_apply_directive, load_pinyin_correction_apply_recognition,
    load_pinyin_correction_enabled, load_pinyin_correction_rules, load_quick_lexicon_group,
    load_quick_lexicon_notice_duration_ms, load_service_mode, load_service_port,
    load_service_provider, load_service_selected_device, load_service_selected_model,
    load_service_server_path, load_service_threads, load_shortcut_directive,
    load_shortcut_paste_shortcut, load_shortcut_quick_lexicon, load_shortcut_quick_open,
    load_shortcut_voice, load_show_directive_notice, load_show_quick_lexicon_notice,
    load_show_recording_indicator, load_strip_trailing_punct,
};
pub use types::{
    AsrLanguage, CloseBehavior, Config, ConfigPatch, INDICATOR_MARGIN_DEFAULT,
    INDICATOR_MARGIN_MAX, INDICATOR_MARGIN_MIN, INDICATOR_OPACITY_DEFAULT, INDICATOR_OPACITY_MAX,
    INDICATOR_OPACITY_MIN, IndicatorAccent, IndicatorPosition, IndicatorShape, IndicatorTheme,
    NumberConversion, PasteShortcut, QUICK_LEXICON_NOTICE_MS_DEFAULT, QUICK_LEXICON_NOTICE_MS_MAX,
    QUICK_LEXICON_NOTICE_MS_MIN, QUICK_LEXICON_NOTICE_MS_STEP, ServiceMode, ServiceProvider,
    ShortcutOutput,
};

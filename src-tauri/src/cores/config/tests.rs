use super::cache::*;
use super::effects::*;
use super::keys::*;
use super::migrate::*;
use super::schema::*;
use super::store::*;
use super::types::*;
use super::*;
use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::cores::locale::Locale;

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
        serde_json::from_value(json!({ "show_recording_indicator": false })).expect("flag parsed");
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
        serde_json::from_value(json!({ "show_quick_lexicon_notice": false })).expect("flag parsed");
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

    let voice: ConfigPatch =
        serde_json::from_value(json!({ "shortcut_voice": "Ctrl+Alt+V" })).expect("voice parsed");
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
        serde_json::from_value(json!({ "shortcut_paste_restore": true })).expect("restore parsed");
    assert_eq!(restore.shortcut_paste_restore, Some(true));

    let paste_shortcut: ConfigPatch =
        serde_json::from_value(json!({ "shortcut_paste_shortcut": "ctrl_shift_v" }))
            .expect("paste shortcut parsed");
    assert_eq!(
        paste_shortcut.shortcut_paste_shortcut,
        Some(PasteShortcut::CtrlShiftV)
    );

    let dirs: ConfigPatch =
        serde_json::from_value(json!({ "custom_model_dirs": { "sense-voice-int8": "/models/a" } }))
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

    let server_path: ConfigPatch =
        serde_json::from_value(json!({ "service_server_path": "  /opt/sherpa-onnx/bin/server  " }))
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
    let mut map = snapshot(&json!({ "locale": "en", "schema_version": CURRENT_SCHEMA_VERSION }));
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

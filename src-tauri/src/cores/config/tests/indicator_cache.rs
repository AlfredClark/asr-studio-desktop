//! 配置中心测试：提醒与指示缓存。

use super::*;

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

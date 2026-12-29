//! 配置中心测试：运行时副作用与补丁规整。

use super::*;

/// 关托盘时“最小化到托盘”无处可去，补丁与存量任一侧触发都要回落弹窗提示
fn minimized(before: &Config) -> Config {
    Config {
        close_behavior: CloseBehavior::MinimizeToTray,
        ..before.clone()
    }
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

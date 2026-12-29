//! 配置中心测试：默认值与补丁。

use super::*;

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

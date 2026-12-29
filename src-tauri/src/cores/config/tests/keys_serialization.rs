//! 配置中心测试：键顺序与序列化。

use super::*;

/// 取键值对清单里的键，便于断言写入覆盖面
fn keys_of(entries: &[(&'static str, Value)]) -> Vec<&'static str> {
    entries.iter().map(|(key, _)| *key).collect()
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

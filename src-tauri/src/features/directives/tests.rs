use super::crud::*;
use super::io::*;
use super::keymap::*;
use super::replay::*;
use super::types::*;
use super::validation::*;
use super::*;
use crate::cores::directives::{
    ActionDirection, Directive, DirectiveAction, DirectivesData, INTERVAL_MS_MAX, TOLERANCE_MAX,
};
use crate::cores::foreground_io;
use crate::features::lexicon::MoveDirection;
use crate::features::output::OutputReport;

fn action(key: &str, direction: ActionDirection) -> DirectiveAction {
    DirectiveAction {
        key: key.to_owned(),
        direction,
    }
}

fn balanced() -> Vec<DirectiveAction> {
    use ActionDirection::{Press, Release};
    vec![
        action("Control", Press),
        action("C", Press),
        action("C", Release),
        action("Control", Release),
    ]
}

fn directive(id: &str, trigger: &str) -> Directive {
    Directive {
        id: id.to_owned(),
        name: String::from(id),
        trigger_text: trigger.to_owned(),
        trigger_pinyin: String::from("ce shi"),
        enabled: true,
        interval_ms: 50,
        tolerance: 0,
        actions: Vec::new(),
        insert_text: None,
    }
}

#[test]
fn balanced_actions_pass() {
    assert!(check_actions_balanced(&balanced()).is_ok());
    assert!(check_actions_balanced(&[]).is_err());
}

#[test]
fn unbalanced_actions_rejected() {
    use ActionDirection::{Press, Release};
    // 残留按下
    assert!(check_actions_balanced(&[action("Control", Press)]).is_err());
    // 无按下先松开
    assert!(check_actions_balanced(&[action("C", Release)]).is_err());
    // 重复按下
    assert!(check_actions_balanced(&[action("C", Press), action("C", Press)]).is_err());
    // 空键名
    assert!(check_actions_balanced(&[action("  ", Press)]).is_err());
}

#[test]
fn trigger_unique_ignores_self() {
    let data = DirectivesData {
        version: 1,
        directives: vec![directive("d-1", "打开记事本")],
    };
    assert!(check_trigger_unique(&data.directives, "打开记事本", None).is_err());
    assert!(check_trigger_unique(&data.directives, "打开记事本", Some("d-1")).is_ok());
    assert!(check_trigger_unique(&data.directives, "关闭窗口", Some("d-1")).is_ok());
}

#[test]
fn trigger_text_normalizes_punct_and_space() {
    assert_eq!(normalize_trigger_text("打开，记事本。"), "打开记事本");
    assert_eq!(normalize_trigger_text("打开,记事本!"), "打开记事本");
    assert_eq!(normalize_trigger_text("  打开 记事本  "), "打开记事本");
    assert_eq!(normalize_trigger_text("，。！？"), "");
}

#[test]
fn trigger_unique_rejects_punct_variants() {
    let data = DirectivesData {
        version: 1,
        directives: vec![directive("d-1", "打开记事本")],
    };
    assert!(check_trigger_unique(&data.directives, "打开，记事本。", None).is_err());
    assert!(check_trigger_unique(&data.directives, "打开记事本。", Some("d-1")).is_ok());
    // 去空后不判重：空值由非空校验拦截，此处不误报
    assert!(check_trigger_unique(&data.directives, "，。！", None).is_ok());
}

#[test]
fn move_target_respects_bounds() {
    use MoveDirection::{Down, Up};
    assert_eq!(move_target(3, 0, Up), None);
    assert_eq!(move_target(3, 0, Down), Some(1));
    assert_eq!(move_target(3, 2, Down), None);
    assert_eq!(move_target(3, 1, Up), Some(0));
    assert_eq!(move_target(1, 0, Down), None);
}

#[test]
fn relocate_moves_to_index() {
    let mut items = vec!["a", "b", "c", "d"];
    relocate(&mut items, 0, 2);
    assert_eq!(items, ["b", "c", "a", "d"]);
    relocate(&mut items, 3, 0);
    assert_eq!(items, ["d", "b", "c", "a"]);
    relocate(&mut items, 1, 1);
    assert_eq!(items, ["d", "b", "c", "a"]);
    relocate(&mut items, 0, 99);
    assert_eq!(items, ["b", "c", "a", "d"]);
    relocate(&mut items, 99, 0);
    assert_eq!(items, ["b", "c", "a", "d"]);
}

#[test]
fn resolve_pinyin_suggests_when_missing() {
    let pinyin = resolve_trigger_pinyin("测试", None).expect("suggests pinyin");
    assert_ne!(pinyin, "");
    assert!(resolve_trigger_pinyin("测试", Some("  ")).is_err());
}

#[test]
fn interval_clamps_to_range() {
    assert_eq!(clamp_interval_ms(50), 50);
    assert_eq!(clamp_interval_ms(0), 0);
    assert_eq!(clamp_interval_ms(99999), INTERVAL_MS_MAX);
}

#[test]
fn tolerance_clamps_to_range() {
    assert_eq!(clamp_tolerance(0), 0);
    assert_eq!(clamp_tolerance(1), 1);
    assert_eq!(clamp_tolerance(2), 2);
    assert_eq!(clamp_tolerance(999), TOLERANCE_MAX);
}

#[test]
fn legacy_directive_without_tolerance_falls_back_to_zero() {
    let raw = serde_json::json!({
        "id": "d-1",
        "name": "测试",
        "trigger_text": "打开记事本",
        "trigger_pinyin": "da kai ji shi ben",
        "enabled": true,
        "interval_ms": 50,
        "actions": [],
    });
    let directive: Directive = serde_json::from_value(raw).expect("legacy row parses");
    assert_eq!(directive.tolerance, 0);
    assert_eq!(directive.insert_text, None);
}

#[test]
fn operation_validation_accepts_keys_or_multiline_text_only() {
    let text = "\n第一行\n\n第二行  \n";
    assert!(check_operation(&balanced(), None).is_ok());
    assert!(check_operation(&[], Some(text)).is_ok());
    // 文本模式与按键序列互斥，纯空白文本拒绝
    assert!(check_operation(&balanced(), Some(text)).is_err());
    assert!(check_operation(&[], Some(" \n\t")).is_err());
    assert!(check_operation(&[], None).is_err());
}

#[test]
fn normalize_insert_text_clears_empty_and_preserves_multiline() {
    let text = String::from("  第一行\n第二行\n");
    assert_eq!(normalize_insert_text(Some(String::new())), None);
    assert_eq!(normalize_insert_text(Some(text.clone())), Some(text));
    assert_eq!(normalize_insert_text(None), None);
}

#[test]
fn enigo_key_maps_registry_ids() {
    for id in [
        "Escape",
        "F1",
        "OEM3",
        "Num1",
        "OEMMinus",
        "Backspace",
        "Divide",
        "Tab",
        "Q",
        "OEM4",
        "Delete",
        "Numpad7",
        "Add",
        "CapsLock",
        "A",
        "OEM1",
        "Return",
        "NumpadEnter",
        "Numpad4",
        "LShift",
        "OEMComma",
        "RShift",
        "UpArrow",
        "Numpad1",
        "LControl",
        "LWin",
        "LMenu",
        "Space",
        "RMenu",
        "RWin",
        "LeftArrow",
        "Numpad0",
        "Decimal",
        "RControl",
        "Super",
    ] {
        assert!(enigo_key(id).is_some(), "missing mapping for {id}");
    }
    // `PrintScr` / `Insert` / `Numlock` / `Pause` 只在 Windows 与 Unix（非 macOS）存在
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    for id in ["PrintScr", "Insert", "Numlock", "Pause"] {
        assert!(enigo_key(id).is_some(), "missing mapping for {id}");
    }
    #[cfg(target_os = "macos")]
    for id in ["PrintScr", "Insert", "Numlock", "Pause"] {
        assert!(enigo_key(id).is_none(), "macOS should not map {id}");
    }
    // `ScrollLock`：Unix（非 macOS）直映，Windows 归并到 `Scroll`，macOS 无映射
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
    assert!(enigo_key("ScrollLock").is_some());
    #[cfg(target_os = "macos")]
    assert!(enigo_key("ScrollLock").is_none());
    assert!(enigo_key("Nope").is_none());
    // `Apps`（菜单键）无 unix 映射，预检直接拒绝；Windows 直映
    #[cfg(not(target_os = "windows"))]
    assert!(enigo_key("Apps").is_none());
    #[cfg(target_os = "windows")]
    assert!(enigo_key("Apps").is_some());
}

#[test]
fn text_replay_helper_does_not_reacquire_foreground_lock() {
    use crate::features::output::{OutputReason, OutputVia};

    let mut directive = directive("d-1", "插入签名");
    directive.actions = Vec::new();
    directive.insert_text = Some(String::from("签名"));
    // 模拟 replay_directive 已持有外层锁：纯文本投递辅助不得再次加锁，否则死锁
    let _guard = foreground_io::lock();
    let report = replay_text_directive(&directive, "签名", |text| {
        assert_eq!(text, "签名");
        Ok(OutputReport {
            via: OutputVia::Clipboard,
            fallback: false,
            reason: OutputReason::AsConfigured,
        })
    })
    .expect("text replay succeeds under held lock");
    assert_eq!(report.executed, 0);
    assert_eq!(
        report.output.expect("output report").via,
        OutputVia::Clipboard
    );
}

#[test]
fn trigger_pinyin_unique_ignores_self() {
    let data = DirectivesData {
        version: 1,
        directives: vec![Directive {
            trigger_pinyin: String::from("da kai ji shi ben"),
            ..directive("d-1", "打开记事本")
        }],
    };
    // 多空格归一后命中
    assert!(check_trigger_pinyin_unique(&data.directives, "da  kai   ji shi ben", None).is_err());
    assert!(
        check_trigger_pinyin_unique(&data.directives, "da kai ji shi ben", Some("d-1")).is_ok()
    );
    assert!(
        check_trigger_pinyin_unique(&data.directives, "guan bi chuang kou", Some("d-1")).is_ok()
    );
}

fn import_entry(name: &str, trigger: &str, pinyin: &str) -> DirectiveExportEntry {
    DirectiveExportEntry {
        name: name.to_owned(),
        trigger_text: trigger.to_owned(),
        trigger_pinyin: pinyin.to_owned(),
        enabled: true,
        interval_ms: 50,
        tolerance: 0,
        actions: balanced(),
        insert_text: None,
    }
}

#[test]
fn parse_directives_export_rejects_bad_format_and_version() {
    let bad_format = r#"{"format":"other","version":1,"directives":[]}"#;
    assert!(parse_directives_export(bad_format).is_err());
    let bad_version = r#"{"format":"asr-studio-directives","version":2,"directives":[]}"#;
    assert!(parse_directives_export(bad_version).is_err());
    let ok = r#"{"format":"asr-studio-directives","version":1,"directives":[]}"#;
    assert!(parse_directives_export(ok).is_ok());
}

#[test]
fn build_imported_directive_validates_like_create() {
    let existing = vec![Directive {
        trigger_pinyin: String::from("ce shi"),
        ..directive("d-1", "打开记事本")
    }];
    // 合法条目通过
    let ok = build_imported_directive(&existing, &import_entry("复制", "复制", "fu zhi"))
        .expect("valid entry imports");
    assert_eq!(ok.name, "复制");
    assert_eq!(ok.trigger_pinyin, Some(String::from("fu zhi")));
    // 空名拒绝
    assert!(build_imported_directive(&existing, &import_entry("", "粘贴", "zhan tie")).is_err());
    // 触发文本重复拒绝
    assert!(
        build_imported_directive(&existing, &import_entry("x", "打开记事本", "da kai")).is_err()
    );
    // 触发拼音重复拒绝
    assert!(build_imported_directive(&existing, &import_entry("x", "全新词", "ce shi")).is_err());
    // 动作不平衡拒绝
    let mut unbalanced = import_entry("x", "全新词", "quan xin ci");
    unbalanced.actions = vec![action("Control", ActionDirection::Press)];
    assert!(build_imported_directive(&existing, &unbalanced).is_err());
    // 空拼音按触发文本自动建议
    let auto = import_entry("记事本二", "打开记事本二", "");
    let built = build_imported_directive(&existing, &auto).expect("pinyin suggested");
    assert_eq!(
        built.trigger_pinyin,
        Some(String::from("da kai ji shi ben er"))
    );
    // 文本指令保留多行文本；与按键混用或纯空白拒绝
    let mut text_entry = import_entry("签名", "插入签名", "cha ru qian ming");
    let signature = String::from("\n第一行\n\n第二行  \n");
    text_entry.actions = Vec::new();
    text_entry.insert_text = Some(signature.clone());
    let built = build_imported_directive(&existing, &text_entry).expect("text directive imports");
    assert_eq!(built.insert_text, Some(signature));
    let mut mixed = text_entry.clone();
    mixed.actions = balanced();
    assert!(build_imported_directive(&existing, &mixed).is_err());
    let mut blank = text_entry;
    blank.insert_text = Some(String::from(" \n"));
    assert!(build_imported_directive(&existing, &blank).is_err());
}

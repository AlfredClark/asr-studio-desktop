//! 配置中心测试：迁移链。

use super::*;

/// 把 JSON fixture 转成迁移链使用的快照
fn snapshot(raw: &Value) -> Map<String, Value> {
    raw.as_object().cloned().expect("fixture is an object")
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

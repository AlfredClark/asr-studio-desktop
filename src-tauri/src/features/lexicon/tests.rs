use super::batch::*;
use super::crud::*;
use super::io::*;
use super::matching::*;
use super::quick_add::*;
use super::types::*;
use super::*;
use crate::cores::lexicon::{LexiconData, LexiconEntry, LexiconGroup};
use crate::cores::pinyin_text::{PINYIN_WORD_PATCH, char_readings};

fn group(id: &str, global: bool) -> LexiconGroup {
    LexiconGroup {
        id: id.to_owned(),
        name: String::from(id),
        is_global: global,
    }
}

fn entry(id: &str, group: &str, text: &str, pinyin: &str, weight: i32) -> LexiconEntry {
    LexiconEntry {
        id: id.to_owned(),
        group_id: group.to_owned(),
        text: text.to_owned(),
        pinyin: pinyin.to_owned(),
        weight,
        enabled: true,
    }
}

/// 无纠正后处理的纯文本断言口径：`apply_detailed` 的文本分量
fn plain(text: &str, resolved: &[ResolvedEntry]) -> String {
    apply_detailed(text, resolved, &std::collections::HashSet::new()).0
}

#[test]
fn parse_pinyin_normalizes_case_and_variants() {
    assert_eq!(parse_pinyin("Quan Li"), vec!["quan", "li"]);
    // 预合成 ü（U+00FC）与分解写法（u + U+0308）都归一为 v
    assert_eq!(parse_pinyin("l\u{fc} se"), vec!["lv", "se"]);
    assert_eq!(parse_pinyin("lu\u{308} se"), vec!["lv", "se"]);
    assert_eq!(parse_pinyin("  "), Vec::<String>::new());
}

#[test]
fn suggest_pinyin_skips_non_han() {
    // 非汉字跳过，只出汉字读音
    assert_eq!(suggest_pinyin("你好A1"), "ni hao");
}

#[test]
fn suggest_pinyin_resolves_heteronym_by_word() {
    // 多音字按词定音，不再逐字取首选
    assert_eq!(suggest_pinyin("一行文字"), "yi hang wen zi");
    assert_eq!(suggest_pinyin("银行"), "yin hang");
    assert_eq!(suggest_pinyin("行动"), "xing dong");
    assert_eq!(suggest_pinyin("重庆"), "chong qing");
}

#[test]
fn pinyin_patch_entries_align_chars_to_syllables() {
    // 补丁字数必须与音节数一致，否则逐字管线会静默截断
    for (word, reading) in PINYIN_WORD_PATCH {
        assert_eq!(
            word.chars().count(),
            reading.split_whitespace().count(),
            "patch entry {word:?} misaligned",
        );
    }
}

#[test]
fn char_readings_applies_patch_before_word_matching() {
    // 补丁优先：整词匹配会把“一行”读错，补丁纠正
    assert_eq!(
        char_readings("大一行文字"),
        vec![
            ('大', "da".to_owned()),
            ('一', "yi".to_owned()),
            ('行', "hang".to_owned()),
            ('文', "wen".to_owned()),
            ('字', "zi".to_owned()),
        ]
    );
    // 非汉字无读音
    assert_eq!(char_readings("A1好"), vec![('好', "hao".to_owned())]);
}

#[test]
fn weight_clamps_to_range() {
    assert_eq!(clamp_weight(1000), 100);
    assert_eq!(clamp_weight(-1000), -100);
    assert_eq!(clamp_weight(0), 0);
}

#[test]
fn correction_expands_homophone_matching() {
    use std::collections::HashSet;

    let groups = vec![group("global", true), group("work", false)];
    // 词条存翘舌读音，识别文本为平舌同音错字
    let entries = vec![entry("w1", "work", "知道", "zhi dao", 0)];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    // 无纠正：平舌文本不命中翘舌词条
    assert_eq!(plain("自道", &resolved), "自道");
    // 开启 z_zh：两侧折叠后命中
    let correction: HashSet<String> =
        HashSet::from([crate::cores::pinyin_correction::RULE_Z_ZH.to_owned()]);
    assert_eq!(apply_detailed("自道", &resolved, &correction).0, "知道");
}

#[test]
fn recognition_gate_requires_all_switches_and_rules() {
    assert!(recognition_correction_enabled(
        true,
        true,
        &["z_zh".to_owned()]
    ));
    assert!(!recognition_correction_enabled(
        false,
        true,
        &["z_zh".to_owned()]
    ));
    assert!(!recognition_correction_enabled(
        true,
        false,
        &["z_zh".to_owned()]
    ));
    assert!(!recognition_correction_enabled(true, true, &[]));
}

#[test]
fn move_target_respects_bounds_and_global_pin() {
    use MoveDirection::{Down, Up};
    // 3 个分组：全局恒置顶于 0，用户组依次为 1、2
    assert_eq!(move_target(3, 1, Up), None);
    assert_eq!(move_target(3, 1, Down), Some(2));
    assert_eq!(move_target(3, 2, Up), Some(1));
    assert_eq!(move_target(3, 2, Down), None);
    // 仅全局组：无处可移
    assert_eq!(move_target(1, 0, Down), None);
}

/// 构造生效组 id 列表；顺序无关（仲裁看分组序号而非传入顺序）
fn active(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn resolve_merges_multiple_groups_with_dedup() {
    let groups = vec![group("global", true), group("work", false)];
    let entries = vec![
        entry("w1", "work", "权力", "quan li", 0),
        // 全局组同字同音：去重，只保留序号更大的那份
        entry("g1", "global", "权力", "quan li", 10),
        entry("g2", "global", "在", "zai", 0),
        // 未启用不参与
        LexiconEntry {
            enabled: false,
            ..entry("g3", "global", "再", "zai", 0)
        },
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    let mut ids: Vec<&str> = resolved.iter().map(|item| item.entry.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec!["g2", "w1"]);
}

#[test]
fn resolve_unions_all_active_groups() {
    let groups = vec![
        group("global", true),
        group("work", false),
        group("dialect", false),
    ];
    let entries = vec![
        entry("w1", "work", "权力", "quan li", 0),
        entry("d1", "dialect", "覅", "fiao", 0),
        entry("g1", "global", "在", "zai", 0),
    ];
    // 多组同时生效：三份并集
    let resolved = resolve_entries(&active(&["work", "dialect"]), &groups, &entries);
    assert_eq!(resolved.len(), 3);
    // 空生效集：只剩全局
    let resolved = resolve_entries(&[], &groups, &entries);
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].entry.id, "g1");
    // 未知分组 id 被忽略
    let resolved = resolve_entries(&active(&["deleted"]), &groups, &entries);
    assert_eq!(resolved.len(), 1);
}

#[test]
fn apply_replaces_homophone_and_skips_identical() {
    let groups = vec![group("global", true), group("work", false)];
    let entries = vec![
        entry("w1", "work", "权力", "quan li", 0),
        entry("w2", "work", "成长", "cheng zhang", 0),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    // 同音错字被纠正
    assert_eq!(plain("全力以赴", &resolved), "权力以赴");
    // 原文本已一致：不改写
    assert_eq!(plain("权力游戏", &resolved), "权力游戏");
    // 无关文本不动
    assert_eq!(plain("今天天气不错", &resolved), "今天天气不错");
}

#[test]
fn apply_prefers_weight_then_group_order() {
    let groups = vec![group("global", true), group("work", false)];
    let entries = vec![
        entry("w-short", "work", "背静", "bei jing", 10),
        entry("w-long", "work", "北京大学", "bei jing da xue", 0),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    // 权重优先：高权重的短词抢占重叠区
    assert_eq!(plain("背景大学", &resolved), "背静大学");
    let entries = vec![
        entry("w-short", "work", "背静", "bei jing", 0),
        entry("w-long", "work", "北京大学", "bei jing da xue", 0),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    // 权重持平：同组内长词优先
    assert_eq!(plain("背景大学", &resolved), "北京大学");
}

#[test]
fn segments_mark_replaced_and_untouched_parts() {
    use super::TextSegmentKind::{Original, Replacement, Unchanged};

    let groups = vec![group("global", true), group("work", false)];
    let entries = vec![
        entry("w1", "work", "权力", "quan li", 0),
        entry("w2", "work", "成长", "cheng zhang", 0),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    let (out, segments) =
        apply_detailed("全力以赴成长", &resolved, &std::collections::HashSet::new());
    assert_eq!(out, "权力以赴成长");
    let kinds: Vec<super::TextSegmentKind> = segments.iter().map(|segment| segment.kind).collect();
    let texts: Vec<&str> = segments
        .iter()
        .map(|segment| segment.text.as_str())
        .collect();
    // 完全一致的“成长”按未改动出，不画线；尾部上下文整段保留
    assert_eq!(kinds, vec![Original, Replacement, Unchanged]);
    assert_eq!(texts, vec!["全", "权力", "以赴成长"]);
}

#[test]
fn changed_middle_trims_common_affixes() {
    // 后缀公共字裁掉：原文仅留变化字，替换文保持完整
    assert_eq!(trim_changed_middle("上海", "桑海"), "上");
    // 前缀公共字同样裁掉
    assert_eq!(trim_changed_middle("开心", "开新"), "心");
    // 无公共首尾：原文整体保留
    assert_eq!(trim_changed_middle("全力", "权力"), "全");
    // 全不相同：原文整体保留
    assert_eq!(trim_changed_middle("你好", "世界"), "你好");
}

#[test]
fn exact_text_locks_span_against_same_pinyin_rival() {
    // 完全一致的词语锁定区间：同音高权重词条也不得改写（分组顺序靠后也不行）
    let groups = vec![
        group("global", true),
        group("older", false),
        group("newer", false),
    ];
    let entries = vec![
        entry("g1", "global", "权利", "quan li", 5),
        entry("o1", "older", "权力", "quan li", 5),
        entry("n1", "newer", "拳力", "quan li", 5),
    ];
    let resolved = resolve_entries(&active(&["older", "newer"]), &groups, &entries);
    assert_eq!(plain("权利", &resolved), "权利");
}

#[test]
fn later_group_wins_correction_tie() {
    // 无完全一致词条时：同权重同音的纠正候选仍按分组顺序（越靠后越优先）
    let groups = vec![
        group("global", true),
        group("older", false),
        group("newer", false),
    ];
    let entries = vec![
        entry("g1", "global", "权利", "quan li", 5),
        entry("o1", "older", "权力", "quan li", 5),
        entry("n1", "newer", "拳力", "quan li", 5),
    ];
    let resolved = resolve_entries(&active(&["older", "newer"]), &groups, &entries);
    // 文本无完全一致项：同权重下靠后分组的纠正候选胜出
    assert_eq!(plain("权立", &resolved), "拳力");
}

#[test]
fn exact_match_beats_correction_homophone() {
    use std::collections::HashSet;

    // 上海 / 桑海：纠正开启时完全一致的词语优先保留，双向皆然
    let groups = vec![group("global", true), group("work", false)];
    let entries = vec![
        entry("w1", "work", "上海", "shang hai", 0),
        entry("w2", "work", "桑海", "sang hai", 10),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    let correction: HashSet<String> =
        HashSet::from([crate::cores::pinyin_correction::RULE_S_SH.to_owned()]);
    assert_eq!(apply_detailed("上海", &resolved, &correction).0, "上海");
    assert_eq!(apply_detailed("桑海", &resolved, &correction).0, "桑海");
}

#[test]
fn correction_prefers_weight_then_insertion_order() {
    use std::collections::HashSet;

    // 纠正候选内部：权重优先；权重持平时先添加者胜
    let groups = vec![group("global", true), group("work", false)];
    let correction: HashSet<String> =
        HashSet::from([crate::cores::pinyin_correction::RULE_S_SH.to_owned()]);
    let entries = vec![
        entry("w1", "work", "上海", "shang hai", 0),
        entry("w2", "work", "桑海", "sang hai", 10),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    // 无完全一致词条：高权重纠正候选胜出
    assert_eq!(apply_detailed("伤海", &resolved, &correction).0, "桑海");
    let entries = vec![
        entry("w1", "work", "上海", "shang hai", 5),
        entry("w2", "work", "桑海", "sang hai", 5),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    // 权重持平：先添加的纠正候选胜出
    assert_eq!(apply_detailed("伤海", &resolved, &correction).0, "上海");
}

#[test]
fn apply_detailed_is_deterministic_across_rebuilds() {
    let groups = vec![group("global", true), group("work", false)];
    let entries = vec![
        entry("w1", "work", "权力", "quan li", 0),
        entry("w2", "work", "成长", "cheng zhang", 0),
    ];
    let resolved = resolve_entries(&active(&["work"]), &groups, &entries);
    // 首调建缓存，次调命中：多次调用结果稳定一致
    assert_eq!(plain("全力以赴", &resolved), "权力以赴");
    assert_eq!(plain("全力以赴", &resolved), "权力以赴");
}

#[test]
fn fingerprint_ignores_resolve_order() {
    let groups = vec![group("global", true), group("work", false)];
    let entries = vec![
        entry("w1", "work", "权力", "quan li", 0),
        entry("w2", "work", "成长", "cheng zhang", 5),
    ];
    let forward = resolve_entries(&active(&["work"]), &groups, &entries);
    let mut reversed = forward.clone();
    reversed.reverse();
    // `resolve_entries` 经 `HashMap` 汇出顺序不定，指纹必须与汇出顺序无关
    assert_eq!(
        fingerprint_entries(&forward),
        fingerprint_entries(&reversed)
    );
    // 落盘顺序即添加顺序：输入顺序不同则 order 不同，指纹必须区分（仲裁结果可能不同）
    let mut reordered = entries.clone();
    reordered.reverse();
    let shuffled = resolve_entries(&active(&["work"]), &groups, &reordered);
    assert_ne!(
        fingerprint_entries(&forward),
        fingerprint_entries(&shuffled)
    );
}

#[test]
fn apply_skips_non_han_without_misalignment() {
    let groups = vec![group("global", true)];
    let entries = vec![entry("g1", "global", "你好", "ni hao", 0)];
    let resolved = resolve_entries(&[], &groups, &entries);
    // 数字与标点跳过但不断错对齐
    assert_eq!(plain("你好2024！", &resolved), "你好2024！");
    assert_eq!(plain("说你好ABC", &resolved), "说你好ABC");
}

fn export_entry(text: &str, pinyin: &str, weight: i32, enabled: bool) -> LexiconExportEntry {
    LexiconExportEntry {
        text: text.to_owned(),
        pinyin: pinyin.to_owned(),
        weight,
        enabled,
    }
}

#[test]
fn export_round_trips_through_json() {
    // 导出体序列化后可解析回原结构
    let payload = build_group_export(
        "工作".to_owned(),
        vec![
            export_entry("权力", "quan li", 5, true),
            export_entry("在", "zai", 0, false),
        ],
    );
    let raw = serde_json::to_string_pretty(&payload).expect("export serializes");
    let parsed = parse_group_export(&raw).expect("export parses back");
    assert_eq!(parsed, payload);
}

#[test]
fn parse_export_rejects_bad_format_version_and_name() {
    // 标识不符拒绝
    let bad_format = r#"{"format":"other","version":1,"name":"工作","entries":[]}"#;
    assert!(parse_group_export(bad_format).is_err());
    // 版本不符拒绝
    let bad_version =
        r#"{"format":"asr-studio-lexicon-group","version":2,"name":"工作","entries":[]}"#;
    assert!(parse_group_export(bad_version).is_err());
    // 空组名拒绝
    let empty_name =
        r#"{"format":"asr-studio-lexicon-group","version":1,"name":"  ","entries":[]}"#;
    assert!(parse_group_export(empty_name).is_err());
    // 非 JSON 拒绝
    assert!(parse_group_export("not json").is_err());
}

#[test]
fn parse_export_applies_entry_defaults() {
    // 缺省字段回落：权重 0、启用开
    let parsed = parse_group_export(
            r#"{"format":"asr-studio-lexicon-group","version":1,"name":"工作","entries":[{"text":"在","pinyin":"zai"}]}"#,
        )
        .expect("defaults apply");
    assert_eq!(parsed.entries, vec![export_entry("在", "zai", 0, true)]);
}

#[test]
fn normalize_import_entries_skips_and_dedups() {
    let (valid, skipped) = normalize_import_entries(&[
        export_entry("权力", "quan  li", 1000, true),
        export_entry("权力", "quan li", 0, true),
        export_entry("  ", "zai", 0, true),
        export_entry("Hello", "", 0, true),
        export_entry("在", "zai", -1000, false),
    ]);
    // 空词面、空拼音（非汉字无建议）、文件内重复各跳过 1
    assert_eq!(skipped, 3);
    // 拼音归一（多空格收缩）、权重钳制
    assert_eq!(valid.len(), 2);
    assert_eq!(valid[0].text, "权力");
    assert_eq!(valid[0].pinyin, "quan li");
    assert_eq!(valid[0].weight, 100);
    assert_eq!(valid[1].text, "在");
    assert_eq!(valid[1].weight, -100);
    assert!(!valid[1].enabled);
}

#[test]
fn import_limits_reject_oversize() {
    assert!(check_import_limits(0, 0).is_ok());
    assert!(check_import_limits(MAX_IMPORT_BYTES, MAX_IMPORT_ENTRIES).is_ok());
    assert!(check_import_limits(MAX_IMPORT_BYTES + 1, 0).is_err());
    assert!(check_import_limits(0, MAX_IMPORT_ENTRIES + 1).is_err());
}

#[test]
fn unique_group_name_suffixes_on_conflict() {
    let existing = vec![
        group("global", true),
        LexiconGroup {
            id: "g1".to_owned(),
            name: "工作".to_owned(),
            is_global: false,
        },
        LexiconGroup {
            id: "g2".to_owned(),
            name: "工作 (2)".to_owned(),
            is_global: false,
        },
    ];
    assert_eq!(unique_group_name(&existing, "生活"), "生活");
    assert_eq!(unique_group_name(&existing, "工作"), "工作 (3)");
}

/// 构造内存词库：分组 + 词条直接装配，复制 / 转移纯函数单测共用
fn lexicon_data(groups: Vec<LexiconGroup>, entries: Vec<LexiconEntry>) -> LexiconData {
    LexiconData {
        version: 1,
        groups,
        entries,
    }
}

fn work_life_data() -> LexiconData {
    lexicon_data(
        vec![
            group("global", true),
            group("work", false),
            group("life", false),
        ],
        vec![
            entry("w1", "work", "权力", "quan li", 5),
            entry("w2", "work", "成长", "cheng zhang", 0),
            entry("l1", "life", "在", "zai", 0),
        ],
    )
}

#[test]
fn copy_entries_duplicates_into_target_with_new_ids() {
    let mut data = work_life_data();
    let summary = copy_entries_in(&mut data, &["w1".to_owned(), "w2".to_owned()], "life")
        .expect("copy succeeds");
    assert_eq!(
        summary,
        LexiconBatchCopySummary {
            copied: 2,
            skipped: 0,
        }
    );
    // 源保留，目标新增（新 id、原属性）
    assert_eq!(
        data.entries.iter().filter(|e| e.group_id == "work").count(),
        2
    );
    let copied: Vec<&LexiconEntry> = data
        .entries
        .iter()
        .filter(|e| e.group_id == "life" && e.text != "在")
        .collect();
    assert_eq!(copied.len(), 2);
    assert!(copied.iter().all(|e| e.id != "w1" && e.id != "w2"));
    assert!(copied.iter().any(|e| e.text == "权力" && e.weight == 5));
}

#[test]
fn copy_entries_skips_target_duplicates() {
    let mut data = work_life_data();
    data.entries
        .push(entry("l2", "life", "权力", "quan  li", 0));
    let summary = copy_entries_in(&mut data, &["w1".to_owned(), "w2".to_owned()], "life")
        .expect("copy succeeds");
    // 多空格拼音归一后命中，"w1" 跳过
    assert_eq!(
        summary,
        LexiconBatchCopySummary {
            copied: 1,
            skipped: 1,
        }
    );
    assert_eq!(
        data.entries.iter().filter(|e| e.group_id == "work").count(),
        2
    );
}

#[test]
fn copy_entries_rejects_unknown_and_same_group() {
    let mut data = work_life_data();
    assert!(copy_entries_in(&mut data, &["missing".to_owned()], "life").is_err());
    assert!(copy_entries_in(&mut data, &["w1".to_owned()], "missing").is_err());
    // 同组复制拒绝，避免转移误删同组词条
    assert!(copy_entries_in(&mut data, &["w1".to_owned()], "work").is_err());
    // 任一失败都不落盘
    assert_eq!(data.entries.len(), 3);
}

#[test]
fn move_entries_copies_then_deletes_sources() {
    let mut data = work_life_data();
    let summary = move_entries_in(&mut data, &["w1".to_owned(), "w2".to_owned()], "life")
        .expect("move succeeds");
    assert_eq!(
        summary,
        LexiconBatchCopySummary {
            copied: 2,
            skipped: 0,
        }
    );
    assert!(data.entries.iter().all(|e| e.id != "w1" && e.id != "w2"));
    assert_eq!(
        data.entries.iter().filter(|e| e.group_id == "life").count(),
        3
    );
}

#[test]
fn move_entries_merges_target_duplicates() {
    let mut data = work_life_data();
    data.entries.push(entry("l2", "life", "权力", "quan li", 0));
    let summary = move_entries_in(&mut data, &["w1".to_owned()], "life").expect("move succeeds");
    // 跳过写入但仍删除源：去重合并
    assert_eq!(
        summary,
        LexiconBatchCopySummary {
            copied: 0,
            skipped: 1,
        }
    );
    assert!(data.entries.iter().all(|e| e.id != "w1"));
    assert_eq!(
        data.entries
            .iter()
            .filter(|e| e.group_id == "life" && e.text == "权力")
            .count(),
        1
    );
}

#[test]
fn quick_add_splits_single_line_and_dedups() {
    let mut data = work_life_data();
    let summary = quick_add_text_in(&mut data, "  在   成长  ", "life");
    assert_eq!(
        summary,
        QuickLexiconSummary {
            added: 1,
            skipped: 1,
            added_texts: vec![String::from("成长")],
        }
    );
    // "在" 已在 life 组，跳过；"成长" 新写入
    assert!(
        data.entries
            .iter()
            .any(|e| e.group_id == "life" && e.text == "成长")
    );
    let added = data
        .entries
        .iter()
        .find(|e| e.group_id == "life" && e.text == "成长")
        .expect("added entry exists");
    assert_eq!(added.pinyin, "cheng zhang");
    assert!(added.enabled);
}

#[test]
fn quick_add_drops_multiline_and_empty() {
    let mut data = work_life_data();
    assert_eq!(
        quick_add_text_in(&mut data, "权力\n成长", "life"),
        QuickLexiconSummary {
            added: 0,
            skipped: 0,
            added_texts: Vec::new(),
        }
    );
    assert_eq!(
        quick_add_text_in(&mut data, "权力\r\n成长", "life"),
        QuickLexiconSummary {
            added: 0,
            skipped: 0,
            added_texts: Vec::new(),
        }
    );
    assert_eq!(
        quick_add_text_in(&mut data, "   ", "life"),
        QuickLexiconSummary {
            added: 0,
            skipped: 0,
            added_texts: Vec::new(),
        }
    );
    assert_eq!(data.entries.len(), 3);
}

#[test]
fn quick_add_skips_non_han_and_falls_back_to_global() {
    let mut data = work_life_data();
    // 非汉字无拼音建议，跳过；未知分组回落全局组并写入
    let summary = quick_add_text_in(&mut data, "123 在", "missing");
    assert_eq!(
        summary,
        QuickLexiconSummary {
            added: 1,
            skipped: 1,
            added_texts: vec![String::from("在")],
        }
    );
    assert!(
        data.entries
            .iter()
            .any(|e| e.group_id == "global" && e.text == "在")
    );
    assert_eq!(data.entries.len(), 4);
}

#[test]
fn quick_add_dedups_within_batch() {
    let mut data = work_life_data();
    let summary = quick_add_text_in(&mut data, "成长 成长", "life");
    assert_eq!(
        summary,
        QuickLexiconSummary {
            added: 1,
            skipped: 1,
            added_texts: vec![String::from("成长")],
        }
    );
    assert_eq!(
        data.entries
            .iter()
            .filter(|e| e.group_id == "life" && e.text == "成长")
            .count(),
        1
    );
}

#[test]
fn quick_add_records_added_texts_in_input_order() {
    let mut data = work_life_data();
    let summary = quick_add_text_in(&mut data, "权力 成长 权力", "life");
    assert_eq!(summary.added, 2);
    assert_eq!(summary.skipped, 1);
    assert_eq!(
        summary.added_texts,
        vec![String::from("权力"), String::from("成长")]
    );
}

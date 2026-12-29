//! 词条批量复制与转移（单事务内存操作）。

use crate::cores::lexicon::{LexiconData, LexiconEntry};

use super::matching::parse_pinyin;
use super::types::LexiconBatchCopySummary;

/// 复制判重键：词面 + `parse_pinyin` 归一连接，与匹配口径一致
pub(super) fn copy_entry_key(text: &str, pinyin: &str) -> (String, String) {
    (text.to_owned(), parse_pinyin(pinyin).join(" "))
}

/// 在内存词库上批量复制：纯函数，可单测；调用方在 `modify` 事务内执行
///
/// 目标分组须存在；未知词条 id 直接拒绝；源与目标同组直接拒绝
/// （前端已过滤，此处兜底，避免转移误删同组词条）
pub(super) fn copy_entries_in(
    data: &mut LexiconData,
    ids: &[String],
    target_group_id: &str,
) -> anyhow::Result<LexiconBatchCopySummary> {
    if !data.groups.iter().any(|group| group.id == target_group_id) {
        anyhow::bail!("unknown lexicon group");
    }
    let mut sources: Vec<LexiconEntry> = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(entry) = data.entries.iter().find(|entry| entry.id == *id) else {
            anyhow::bail!("unknown lexicon entry");
        };
        sources.push(entry.clone());
    }
    if sources
        .iter()
        .any(|entry| entry.group_id == target_group_id)
    {
        anyhow::bail!("cannot copy entries into their own group");
    }
    let mut seen: std::collections::HashSet<(String, String)> = data
        .entries
        .iter()
        .filter(|entry| entry.group_id == target_group_id)
        .map(|entry| copy_entry_key(&entry.text, &entry.pinyin))
        .collect();
    let mut copied = 0_u32;
    let mut skipped = 0_u32;
    for source in &sources {
        if !seen.insert(copy_entry_key(&source.text, &source.pinyin)) {
            skipped = skipped.saturating_add(1);
            continue;
        }
        data.entries.push(LexiconEntry {
            id: crate::cores::lexicon::new_entry_id(&data.entries),
            group_id: target_group_id.to_owned(),
            text: source.text.clone(),
            pinyin: source.pinyin.clone(),
            weight: source.weight,
            enabled: source.enabled,
        });
        copied = copied.saturating_add(1);
    }
    Ok(LexiconBatchCopySummary { copied, skipped })
}

/// 批量复制词条到其他分组：单事务全有或全无；源词条原样保留
pub fn copy_entries(
    app: &tauri::AppHandle,
    ids: &[String],
    target_group_id: &str,
) -> anyhow::Result<LexiconBatchCopySummary> {
    if ids.is_empty() {
        return Ok(LexiconBatchCopySummary {
            copied: 0,
            skipped: 0,
        });
    }
    crate::cores::lexicon::modify(app, |data| copy_entries_in(data, ids, target_group_id))
}

/// 在内存词库上批量转移：先复制后删源，纯函数，可单测；调用方在 `modify` 事务内执行
///
/// 目标组重复的跳过写入但仍删除源（去重合并），与复制共用同一判重口径
pub(super) fn move_entries_in(
    data: &mut LexiconData,
    ids: &[String],
    target_group_id: &str,
) -> anyhow::Result<LexiconBatchCopySummary> {
    let summary = copy_entries_in(data, ids, target_group_id)?;
    data.entries
        .retain(|entry| !ids.iter().any(|id| id == &entry.id));
    Ok(summary)
}

/// 批量转移词条到其他分组：单事务全有或全无；先写入目标组再删源
pub fn move_entries(
    app: &tauri::AppHandle,
    ids: &[String],
    target_group_id: &str,
) -> anyhow::Result<LexiconBatchCopySummary> {
    if ids.is_empty() {
        return Ok(LexiconBatchCopySummary {
            copied: 0,
            skipped: 0,
        });
    }
    crate::cores::lexicon::modify(app, |data| move_entries_in(data, ids, target_group_id))
}

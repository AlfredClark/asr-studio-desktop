//! 词库分组与词条的 CRUD、排序与生效分组管理。

use crate::cores::lexicon::{LexiconEntry, LexiconGroup};
use crate::cores::pinyin_text::suggest_pinyin;

use super::matching::parse_pinyin;

use super::types::{LexiconSnapshot, MoveDirection, WEIGHT_MAX, WEIGHT_MIN};

/// 权重钳制：`-100..=100`，越界写入时收敛
pub fn clamp_weight(weight: i32) -> i32 {
    weight.clamp(WEIGHT_MIN, WEIGHT_MAX)
}

/// 列出词库快照：分组 + 词条 + 生效组 id 列表，前端一次拉全
pub fn list_snapshot(app: &tauri::AppHandle) -> LexiconSnapshot {
    let data = crate::cores::lexicon::load_data(app);
    LexiconSnapshot {
        version: data.version,
        groups: data.groups,
        entries: data.entries,
        active_group_ids: crate::cores::config::load_active_lexicon_groups(app),
    }
}

/// 新建分组：名 trim 后非空；返回新建分组
pub fn create_group(app: &tauri::AppHandle, name: &str) -> anyhow::Result<LexiconGroup> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        anyhow::bail!("lexicon group name must not be empty");
    }
    crate::cores::lexicon::modify(app, |data| {
        let group = LexiconGroup {
            id: crate::cores::lexicon::new_group_id(&data.groups),
            name,
            is_global: false,
        };
        data.groups.push(group.clone());
        Ok(group)
    })
}

/// 重命名分组：全局组拒绝，未知 id 拒绝
pub fn rename_group(app: &tauri::AppHandle, id: &str, name: &str) -> anyhow::Result<()> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        anyhow::bail!("lexicon group name must not be empty");
    }
    crate::cores::lexicon::modify(app, |data| {
        let Some(group) = data.groups.iter_mut().find(|group| group.id == id) else {
            anyhow::bail!("unknown lexicon group");
        };
        if group.is_global {
            anyhow::bail!("global lexicon group cannot be renamed");
        }
        group.name = name;
        Ok(())
    })?;
    Ok(())
}

/// 删除分组：全局组拒绝；级联删除其词条；删的是生效分组则将其移出生效集
pub fn delete_group(app: &tauri::AppHandle, id: &str) -> anyhow::Result<()> {
    if id == crate::cores::lexicon::GLOBAL_GROUP_ID {
        anyhow::bail!("global lexicon group cannot be deleted");
    }
    crate::cores::lexicon::modify(app, |data| {
        if !data.groups.iter().any(|group| group.id == id) {
            anyhow::bail!("unknown lexicon group");
        }
        data.groups.retain(|group| group.id != id);
        data.entries.retain(|entry| entry.group_id != id);
        Ok(())
    })?;
    let mut active = crate::cores::config::load_active_lexicon_groups(app);
    let before = active.len();
    active.retain(|active_id| active_id != id);
    if active.len() != before {
        crate::cores::config::update(
            app,
            &crate::cores::config::ConfigPatch {
                active_lexicon_groups: Some(active),
                ..Default::default()
            },
        )?;
    }
    Ok(())
}

/// 移动分组：仅在用户分组之间换位，全局组恒置顶不可移动也不可越过；
/// 触顶 / 触底时原地不动（不报错，前端据此禁用对应菜单项）
pub fn move_group(
    app: &tauri::AppHandle,
    id: &str,
    direction: MoveDirection,
) -> anyhow::Result<()> {
    if id == crate::cores::lexicon::GLOBAL_GROUP_ID {
        anyhow::bail!("global lexicon group cannot be moved");
    }
    crate::cores::lexicon::modify(app, |data| {
        let Some(pos) = data.groups.iter().position(|group| group.id == id) else {
            anyhow::bail!("unknown lexicon group");
        };
        if let Some(target) = move_target(data.groups.len(), pos, direction) {
            data.groups.swap(pos, target);
        }
        Ok(())
    })?;
    Ok(())
}

/// 移动目标序号：`None` 表示原地不动（触顶 / 触底 / 将越过全局组）；
/// 全局组恒置顶（序号 0），任何移动不得落到 0
pub(super) fn move_target(len: usize, pos: usize, direction: MoveDirection) -> Option<usize> {
    let target = match direction {
        MoveDirection::Up if pos > 1 => pos - 1,
        MoveDirection::Down if pos + 1 < len => pos + 1,
        _ => return None,
    };
    (target != 0).then_some(target)
}

/// 设置生效分组集合：空即仅全局组生效；未知 id 直接拒绝（`"global"` 无需落盘，恒生效）
pub fn set_active_groups(app: &tauri::AppHandle, ids: &[String]) -> anyhow::Result<()> {
    let known: Vec<String> = crate::cores::lexicon::load_data(app)
        .groups
        .iter()
        .filter(|group| !group.is_global)
        .map(|group| group.id.clone())
        .collect();
    let mut deduped: Vec<String> = Vec::new();
    for id in ids.iter().map(|id| id.trim()) {
        if id.is_empty() || id == crate::cores::lexicon::GLOBAL_GROUP_ID {
            continue;
        }
        if !known.iter().any(|known_id| known_id == id) {
            anyhow::bail!("unknown lexicon group");
        }
        if !deduped.iter().any(|kept| kept == id) {
            deduped.push(id.to_owned());
        }
    }
    crate::cores::config::update(
        app,
        &crate::cores::config::ConfigPatch {
            active_lexicon_groups: Some(deduped),
            ..Default::default()
        },
    )?;
    Ok(())
}

/// 新建词条：分组须存在；词面非空；拼音缺省时自动建议，解析后为空则拒绝；
/// 权重钳制到 `[-100, 100]`，启用默认开
pub fn create_entry(
    app: &tauri::AppHandle,
    group_id: &str,
    text: &str,
    pinyin: Option<&str>,
    weight: Option<i32>,
    enabled: Option<bool>,
) -> anyhow::Result<LexiconEntry> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        anyhow::bail!("lexicon entry text must not be empty");
    }
    let syllables = pinyin.map_or_else(|| parse_pinyin(&suggest_pinyin(&text)), parse_pinyin);
    if syllables.is_empty() {
        anyhow::bail!("lexicon entry pinyin must not be empty");
    }
    crate::cores::lexicon::modify(app, |data| {
        if !data.groups.iter().any(|group| group.id == group_id) {
            anyhow::bail!("unknown lexicon group");
        }
        let entry = LexiconEntry {
            id: crate::cores::lexicon::new_entry_id(&data.entries),
            group_id: group_id.to_owned(),
            text,
            pinyin: syllables.join(" "),
            weight: weight.map_or_default(clamp_weight),
            enabled: enabled.unwrap_or(true),
        };
        data.entries.push(entry.clone());
        Ok(entry)
    })
}

/// 更新词条：各字段缺省即不改；词面/拼音非空校验、拼音重解析、权重钳制、分组须存在
#[allow(clippy::too_many_arguments)]
pub fn update_entry(
    app: &tauri::AppHandle,
    id: &str,
    group_id: Option<&str>,
    text: Option<&str>,
    pinyin: Option<&str>,
    weight: Option<i32>,
    enabled: Option<bool>,
) -> anyhow::Result<LexiconEntry> {
    crate::cores::lexicon::modify(app, |data| {
        if let Some(target) = group_id
            && !data.groups.iter().any(|group| group.id == target)
        {
            anyhow::bail!("unknown lexicon group");
        }
        let Some(entry) = data.entries.iter_mut().find(|entry| entry.id == id) else {
            anyhow::bail!("unknown lexicon entry");
        };
        if let Some(group_id) = group_id {
            group_id.clone_into(&mut entry.group_id);
        }
        if let Some(text) = text {
            let text = text.trim().to_owned();
            if text.is_empty() {
                anyhow::bail!("lexicon entry text must not be empty");
            }
            entry.text = text;
        }
        if let Some(pinyin) = pinyin {
            let syllables = parse_pinyin(pinyin);
            if syllables.is_empty() {
                anyhow::bail!("lexicon entry pinyin must not be empty");
            }
            entry.pinyin = syllables.join(" ");
        }
        if let Some(weight) = weight {
            entry.weight = clamp_weight(weight);
        }
        if let Some(enabled) = enabled {
            entry.enabled = enabled;
        }
        Ok(entry.clone())
    })
}

/// 删除词条
pub fn delete_entry(app: &tauri::AppHandle, id: &str) -> anyhow::Result<()> {
    crate::cores::lexicon::modify(app, |data| {
        if !data.entries.iter().any(|entry| entry.id == id) {
            anyhow::bail!("unknown lexicon entry");
        }
        data.entries.retain(|entry| entry.id != id);
        Ok(())
    })?;
    Ok(())
}

/// 批量删除词条：单事务全有或全无（未知 id 直接拒绝、不落盘）；返回删除数
pub fn delete_entries(app: &tauri::AppHandle, ids: &[String]) -> anyhow::Result<u32> {
    if ids.is_empty() {
        return Ok(0);
    }
    crate::cores::lexicon::modify(app, |data| {
        for id in ids {
            if !data.entries.iter().any(|entry| entry.id == *id) {
                anyhow::bail!("unknown lexicon entry");
            }
        }
        let before = data.entries.len();
        data.entries
            .retain(|entry| !ids.iter().any(|id| id == &entry.id));
        Ok(u32::try_from(before - data.entries.len()).unwrap_or(u32::MAX))
    })
}

/// 批量启用 / 禁用词条：单事务全有或全无；返回更新数（状态本就一致的也计数）
pub fn set_entries_enabled(
    app: &tauri::AppHandle,
    ids: &[String],
    enabled: bool,
) -> anyhow::Result<u32> {
    if ids.is_empty() {
        return Ok(0);
    }
    crate::cores::lexicon::modify(app, |data| {
        for id in ids {
            if !data.entries.iter().any(|entry| entry.id == *id) {
                anyhow::bail!("unknown lexicon entry");
            }
        }
        let mut updated = 0_u32;
        for entry in data
            .entries
            .iter_mut()
            .filter(|entry| ids.iter().any(|id| id == &entry.id))
        {
            entry.enabled = enabled;
            updated = updated.saturating_add(1);
        }
        Ok(updated)
    })
}

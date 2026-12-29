//! 指令 CRUD、排序移动与生效校验编排。

use crate::cores::directives::Directive;
use crate::features::lexicon::MoveDirection;

use super::types::{DirectivePatch, NewDirective};
use super::validation::{
    check_operation, check_trigger_pinyin_unique, check_trigger_unique, clamp_interval_ms,
    clamp_tolerance, normalize_insert_text, normalize_trigger_text, resolve_trigger_pinyin,
};

/// 列出全部指令：数组顺序即展示顺序，前端一次拿全
pub fn list_directives(app: &tauri::AppHandle) -> Vec<Directive> {
    crate::cores::directives::load_data(app).directives
}

/// 新建指令：名与触发文本非空、触发文本唯一、动作平衡
pub fn create_directive(app: &tauri::AppHandle, input: NewDirective) -> anyhow::Result<Directive> {
    let name = input.name.trim().to_owned();
    if name.is_empty() {
        anyhow::bail!("directive name must not be empty");
    }
    let trigger_text = input.trigger_text.trim().to_owned();
    if trigger_text.is_empty() || normalize_trigger_text(&trigger_text).is_empty() {
        anyhow::bail!("directive trigger text must not be empty");
    }
    let trigger_pinyin = resolve_trigger_pinyin(&trigger_text, input.trigger_pinyin.as_deref())?;
    let insert_text = normalize_insert_text(input.insert_text);
    check_operation(&input.actions, insert_text.as_deref())?;
    crate::cores::directives::modify(app, |data| {
        check_trigger_unique(&data.directives, &trigger_text, None)?;
        check_trigger_pinyin_unique(&data.directives, &trigger_pinyin, None)?;
        let directive = Directive {
            id: crate::cores::directives::new_directive_id(&data.directives),
            name,
            trigger_text,
            trigger_pinyin,
            enabled: input.enabled,
            interval_ms: clamp_interval_ms(input.interval_ms),
            tolerance: clamp_tolerance(input.tolerance),
            actions: input.actions,
            insert_text,
        };
        data.directives.push(directive.clone());
        Ok(directive)
    })
}

/// 更新指令：各字段缺省即不改；触发文本变更时重查唯一；合并完整候选后按最终操作模式校验
pub fn update_directive(
    app: &tauri::AppHandle,
    id: &str,
    patch: DirectivePatch,
) -> anyhow::Result<Directive> {
    if let Some(name) = patch.name.as_deref()
        && name.trim().is_empty()
    {
        anyhow::bail!("directive name must not be empty");
    }
    if let Some(trigger_text) = patch.trigger_text.as_deref()
        && (trigger_text.trim().is_empty() || normalize_trigger_text(trigger_text).is_empty())
    {
        anyhow::bail!("directive trigger text must not be empty");
    }
    let trigger_pinyin = match (
        patch.trigger_text.as_deref(),
        patch.trigger_pinyin.as_deref(),
    ) {
        (None, None) => None,
        // 触发文本变更而拼音缺省：按新文本自动建议；其余按显式拼音重解析
        (text, pinyin) => Some(resolve_trigger_pinyin(text.unwrap_or_default(), pinyin)?),
    };
    crate::cores::directives::modify(app, |data| {
        if let Some(text) = patch.trigger_text.as_deref() {
            check_trigger_unique(&data.directives, text, Some(id))?;
        }
        if let Some(pinyin) = trigger_pinyin.as_deref() {
            check_trigger_pinyin_unique(&data.directives, pinyin, Some(id))?;
        }
        let Some(index) = data.directives.iter().position(|item| item.id == id) else {
            anyhow::bail!("unknown directive");
        };
        let mut candidate = data.directives[index].clone();
        if let Some(name) = patch.name.as_deref() {
            name.trim().clone_into(&mut candidate.name);
        }
        if let Some(trigger_text) = patch.trigger_text.as_deref() {
            trigger_text.trim().clone_into(&mut candidate.trigger_text);
        }
        if let Some(pinyin) = trigger_pinyin {
            candidate.trigger_pinyin = pinyin;
        }
        if let Some(enabled) = patch.enabled {
            candidate.enabled = enabled;
        }
        if let Some(interval_ms) = patch.interval_ms {
            candidate.interval_ms = clamp_interval_ms(interval_ms);
        }
        if let Some(tolerance) = patch.tolerance {
            candidate.tolerance = clamp_tolerance(tolerance);
        }
        if let Some(actions) = patch.actions {
            candidate.actions = actions;
        }
        if let Some(insert_text) = patch.insert_text {
            candidate.insert_text = normalize_insert_text(Some(insert_text));
        }
        check_operation(&candidate.actions, candidate.insert_text.as_deref())?;
        data.directives[index] = candidate.clone();
        Ok(candidate)
    })
}

/// 删除指令：未知 id 拒绝
pub fn delete_directive(app: &tauri::AppHandle, id: &str) -> anyhow::Result<()> {
    crate::cores::directives::modify(app, |data| {
        if !data.directives.iter().any(|item| item.id == id) {
            anyhow::bail!("unknown directive");
        }
        data.directives.retain(|item| item.id != id);
        Ok(())
    })?;
    Ok(())
}

/// 移动目标序号：`None` 表示原地不动（触顶 / 触底）；纯函数，可单测
pub const fn move_target(len: usize, pos: usize, direction: MoveDirection) -> Option<usize> {
    match direction {
        MoveDirection::Up if pos > 0 => Some(pos - 1),
        MoveDirection::Down if pos + 1 < len => Some(pos + 1),
        _ => None,
    }
}

/// 定点换位核心：移除 `from` 后插入 `to`（越界钳制，原地不动直接返回）；纯函数，可单测
pub fn relocate<T>(items: &mut Vec<T>, from: usize, to: usize) {
    if from >= items.len() || from == to {
        return;
    }
    let item = items.remove(from);
    let clamped = to.min(items.len());
    items.insert(clamped, item);
}

/// 移动指令到指定序号：拖拽排序用；越界钳制，原地不动直接返回
pub fn move_directive_to(app: &tauri::AppHandle, id: &str, index: u32) -> anyhow::Result<()> {
    crate::cores::directives::modify(app, |data| {
        let Some(pos) = data.directives.iter().position(|item| item.id == id) else {
            anyhow::bail!("unknown directive");
        };
        relocate(&mut data.directives, pos, index as usize);
        Ok(())
    })?;
    Ok(())
}

/// 移动指令：列表内换位；触顶 / 触底原地不动
pub fn move_directive(
    app: &tauri::AppHandle,
    id: &str,
    direction: MoveDirection,
) -> anyhow::Result<()> {
    crate::cores::directives::modify(app, |data| {
        let Some(pos) = data.directives.iter().position(|item| item.id == id) else {
            anyhow::bail!("unknown directive");
        };
        if let Some(target) = move_target(data.directives.len(), pos, direction) {
            data.directives.swap(pos, target);
        }
        Ok(())
    })?;
    Ok(())
}

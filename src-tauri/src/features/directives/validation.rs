//! 指令校验、归一化与触发拼音解析。

use crate::cores::directives::{
    ActionDirection, Directive, DirectiveAction, INTERVAL_MS_MAX, INTERVAL_MS_MIN, TOLERANCE_MAX,
    TOLERANCE_MIN,
};
use crate::features::lexicon::{parse_pinyin, suggest_pinyin};

/// 间隔钳制：`INTERVAL_MS_MIN..=INTERVAL_MS_MAX`
pub fn clamp_interval_ms(interval_ms: u32) -> u32 {
    interval_ms.clamp(INTERVAL_MS_MIN, INTERVAL_MS_MAX)
}

/// 容错钳制：`TOLERANCE_MIN..=TOLERANCE_MAX`
pub fn clamp_tolerance(tolerance: u32) -> u32 {
    tolerance.clamp(TOLERANCE_MIN, TOLERANCE_MAX)
}

/// 动作序列平衡校验：非空；键名非空；`Release` 须有前序未配对的 `Press`；
/// 同一键不可重复按下；结束时不允许残留按下。纯函数，可单测
pub fn check_actions_balanced(actions: &[DirectiveAction]) -> anyhow::Result<()> {
    use std::collections::HashSet;

    if actions.is_empty() {
        anyhow::bail!("directive actions must not be empty");
    }

    let mut held: HashSet<&str> = HashSet::new();
    for action in actions {
        let key = action.key.trim();
        if key.is_empty() {
            anyhow::bail!("directive action key must not be empty");
        }
        match action.direction {
            ActionDirection::Press => {
                if !held.insert(key) {
                    anyhow::bail!("directive key pressed twice without release");
                }
            }
            ActionDirection::Release => {
                if !held.remove(key) {
                    anyhow::bail!("directive key released without press");
                }
            }
        }
    }
    if !held.is_empty() {
        anyhow::bail!("directive keys still held at the end");
    }
    Ok(())
}

/// 插入文本归一：空串视为清除（按键模式）；非空文本原样保留（含换行与首尾空白）
pub fn normalize_insert_text(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.is_empty())
}

/// 操作模式校验：有文本则必须无按键事件且文本非纯空白；无文本则沿用按键序列平衡校验
pub fn check_operation(
    actions: &[DirectiveAction],
    insert_text: Option<&str>,
) -> anyhow::Result<()> {
    let Some(text) = insert_text else {
        return check_actions_balanced(actions);
    };
    if text.trim().is_empty() {
        anyhow::bail!("directive insert text must not be empty");
    }
    if !actions.is_empty() {
        anyhow::bail!("directive insert text cannot be combined with key actions");
    }
    Ok(())
}

/// 触发文本归一：仅保留字母与数字，去标点/符号/空白；与前端 `normalizeDirectiveText` 同口径。
///
/// 前端用 Unicode 属性类 `[\p{P}\p{S}\s]` 做减法，本处用 `is_alphanumeric` 做加法；
/// 字母数字输入下两者等价，差异仅在极少见的标记/格式字符（触发词基本不出现），可接受。
/// 纯函数，可单测
pub fn normalize_trigger_text(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// 触发文本唯一校验：去标点/符号/空白后比对，更新时排除自身。纯函数，可单测
pub fn check_trigger_unique(
    directives: &[Directive],
    text: &str,
    exclude_id: Option<&str>,
) -> anyhow::Result<()> {
    let key = normalize_trigger_text(text);
    if key.is_empty() {
        return Ok(());
    }
    if directives.iter().any(|directive| {
        normalize_trigger_text(&directive.trigger_text) == key
            && Some(directive.id.as_str()) != exclude_id
    }) {
        anyhow::bail!("directive trigger text already exists");
    }
    Ok(())
}

/// 触发拼音唯一校验：归一后比对，更新时排除自身。纯函数，可单测
pub fn check_trigger_pinyin_unique(
    directives: &[Directive],
    pinyin: &str,
    exclude_id: Option<&str>,
) -> anyhow::Result<()> {
    let key = parse_pinyin(pinyin).join(" ");
    if directives.iter().any(|directive| {
        directive.trigger_pinyin == key && Some(directive.id.as_str()) != exclude_id
    }) {
        anyhow::bail!("directive trigger pinyin already exists");
    }
    Ok(())
}

/// 解析触发拼音：显式值重解析，缺省按触发文本自动建议；解析后为空则拒绝
pub fn resolve_trigger_pinyin(text: &str, pinyin: Option<&str>) -> anyhow::Result<String> {
    let syllables = pinyin.map_or_else(|| parse_pinyin(&suggest_pinyin(text)), parse_pinyin);
    if syllables.is_empty() {
        anyhow::bail!("directive trigger pinyin must not be empty");
    }
    Ok(syllables.join(" "))
}

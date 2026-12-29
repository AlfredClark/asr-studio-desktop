//! 词库对外类型：移动方向、匹配片段、快照与批量/快捷收录统计。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::cores::lexicon::{LexiconEntry, LexiconGroup};

/// 分组移动方向：上移（更靠前）/ 下移（更靠后，仲裁时更优先）
///
/// 全局组恒置顶，不可移动；与其相邻的上移视为原地不动
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MoveDirection {
    /// 上移：序号减小
    Up,
    /// 下移：序号增大，仲裁时更优先
    Down,
}

/// 权重上下界：UI 步进与写入钳制共用
pub const WEIGHT_MIN: i32 = -100;
/// 权重上下界：UI 步进与写入钳制共用
pub const WEIGHT_MAX: i32 = 100;

/// 文本片段种类：识别记录可视化后处理过程的依据
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TextSegmentKind {
    /// 未改动原文
    Unchanged,
    /// 被替换的原文中实际变化的部分（首尾公共字已裁掉，前端删除线展示）
    Original,
    /// 替换后的文本（前端加粗展示）
    Replacement,
}

/// 文本片段：原文完全一致的命中按 `Unchanged` 出，不画线
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TextSegment {
    /// 片段种类
    pub kind: TextSegmentKind,
    /// 片段文本
    pub text: String,
}

/// 已接受替换的字符区间：供片段构建与句末标点截断共用
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedSpan {
    /// 起始字符下标（含）
    pub char_start: usize,
    /// 结束字符下标（不含）
    pub char_end: usize,
    /// 被替换的原文
    pub original: String,
    /// 替换后的文本
    pub replacement: String,
}

/// 词库快照：分组 + 词条 + 生效组 id 列表，前端一次拉全（命令返回体）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LexiconSnapshot {
    /// 结构版本
    pub version: u32,
    /// 分组（含全局组）
    pub groups: Vec<LexiconGroup>,
    /// 词条
    pub entries: Vec<LexiconEntry>,
    /// 生效分组 id 列表（空即仅全局组生效）
    pub active_group_ids: Vec<String>,
}

/// 解析出的生效词条：附带所属分组在分组列表中的序号（越大越靠后，仲裁时优先）；
/// 全局组恒置顶（序号最小），同权重下天然靠后；`order` 为词条在落盘数组中的下标，即添加顺序
#[derive(Debug, Clone, Copy)]
pub struct ResolvedEntry<'a> {
    /// 词条
    pub entry: &'a LexiconEntry,
    /// 所属分组序号
    pub rank: usize,
    /// 添加顺序（落盘下标，越小越先添加）
    pub order: usize,
}

/// 批量复制 / 转移的落盘统计：实际写入数 + 目标组判重跳过数（命令返回体）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LexiconBatchCopySummary {
    /// 成功写入目标分组的词条数
    pub copied: u32,
    /// 目标组内（词面 + 归一拼音）命中已存在而跳过数
    pub skipped: u32,
}

/// 快捷词库的落盘统计：实际写入数 + 跳过数（重复 / 空拼音 / 空 token）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct QuickLexiconSummary {
    /// 成功写入目标分组的词条数
    pub added: u32,
    /// 跳过数（目标组重复、本批重复、拼音为空）
    pub skipped: u32,
    /// 本次实际新增的词条文本（用于浮窗收录提醒，不返回原始选中文本）
    pub added_texts: Vec<String>,
}

//! 指令新建与局部更新输入类型。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::cores::directives::DirectiveAction;

/// 新建指令输入：拼音缺省时按触发文本自动建议
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct NewDirective {
    /// 展示名
    pub name: String,
    /// 触发文本
    pub trigger_text: String,
    /// 触发拼音（空格分隔），缺省自动建议
    pub trigger_pinyin: Option<String>,
    /// 是否启用
    pub enabled: bool,
    /// 事件间隔毫秒（触发回放时每个事件前等待）
    pub interval_ms: u32,
    /// 拼音容错：允许的最大音节编辑距离；0 为关闭
    pub tolerance: u32,
    /// 按键事件序列
    pub actions: Vec<DirectiveAction>,
    /// 插入文本：`None` 为按键模式，`Some` 为文本模式
    pub insert_text: Option<String>,
}

/// 更新指令输入：各字段缺省即不改
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DirectivePatch {
    /// 展示名
    pub name: Option<String>,
    /// 触发文本
    pub trigger_text: Option<String>,
    /// 触发拼音（空格分隔）
    pub trigger_pinyin: Option<String>,
    /// 是否启用
    pub enabled: Option<bool>,
    /// 事件间隔毫秒
    pub interval_ms: Option<u32>,
    /// 拼音容错：允许的最大音节编辑距离；缺省即不改
    pub tolerance: Option<u32>,
    /// 按键事件序列（整包替换）
    pub actions: Option<Vec<DirectiveAction>>,
    /// 插入文本：`None` 不改；`Some("")` 清除文本回到按键模式；`Some(text)` 设为文本模式
    pub insert_text: Option<String>,
}

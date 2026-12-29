//! 指示器快照与活动/通知枚举类型。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::cores::config::{IndicatorAccent, IndicatorPosition, IndicatorShape, IndicatorTheme};

/// 指示活动状态：落盘/快照使用 `snake_case`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorActivity {
    /// 空闲
    #[default]
    Idle,
    /// 正在录音
    Recording,
    /// 正在识别/转写
    Recognizing,
    /// 正在执行指令（匹配或回放阶段）
    ExecutingDirective,
    /// 短暂通知（如快捷收录结果）
    Notice,
}

impl IndicatorActivity {
    /// 转为原子存储值
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Recording => 1,
            Self::Recognizing => 2,
            Self::ExecutingDirective => 3,
            Self::Notice => 4,
        }
    }

    /// 从原子值恢复；未知值回落空闲
    pub const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Recording,
            2 => Self::Recognizing,
            3 => Self::ExecutingDirective,
            4 => Self::Notice,
            _ => Self::Idle,
        }
    }
}

/// 识别态展示文案对应的触发场景：普通文本识别或指令匹配
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorRecognitionKind {
    /// 常规语音文本识别（快捷键语音 / 测试转写）
    #[default]
    Text,
    /// 指令触发匹配（原始文本转写）
    Directive,
}

impl IndicatorRecognitionKind {
    /// 转为原子存储值
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Text => 0,
            Self::Directive => 1,
        }
    }

    /// 从原子值恢复；未知值回落文本识别
    pub const fn from_u8(value: u8) -> Self {
        if value == 1 {
            Self::Directive
        } else {
            Self::Text
        }
    }
}

/// 短暂通知类型：决定前端文案（收录结果 / 指令执行结果 / 指令未命中）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorNoticeKind {
    /// 快捷收录结果
    QuickLexicon,
    /// 指令执行结果
    Directive,
    /// 指令未命中
    DirectiveMissed,
}

/// 结构化通知载荷：后端只提供类型与业务文本，具体文案由前端 i18n 组装
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct IndicatorNotice {
    /// 通知类型
    pub kind: IndicatorNoticeKind,
    /// 业务文本（实际新增词条或指令名）
    pub text: String,
}

/// 只读快照：供悬浮页与主窗口兜底轮询
// 扁平只读 DTO：多个独立布尔字段直接对应前端样式/能力开关，拆枚举反而增加映射成本
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct IndicatorSnapshot {
    /// 展示态（包含隐藏宽限期的最后活动状态）
    pub activity: IndicatorActivity,
    /// 最新音频电平（0..1）
    pub level: f32,
    /// 当前是否由悬浮窗承担指示
    pub overlay_available: bool,
    /// 悬浮窗样式是否不透明（Linux 无合成器透明回退）
    pub opaque: bool,
    /// 悬浮指示强调色
    pub accent: IndicatorAccent,
    /// 悬浮指示背景不透明度（百分比，25..=100）
    pub opacity: u8,
    /// 悬浮指示圆角形态
    pub shape: IndicatorShape,
    /// 悬浮指示主题（深色 / 浅色 / 跟随系统）
    pub theme: IndicatorTheme,
    /// 悬浮指示是否显示描边
    pub border: bool,
    /// 当前识别态对应场景（文本 / 指令），仅识别态生效
    pub recognizing_kind: IndicatorRecognitionKind,
    /// 当前通知（仅通知态有值）
    pub notice: Option<IndicatorNotice>,
    /// 录制指示配置开关是否开启
    pub enabled: bool,
}

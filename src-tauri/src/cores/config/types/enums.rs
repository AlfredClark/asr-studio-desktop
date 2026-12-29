//! 配置枚举类型与标签解析。

use serde::{Deserialize, Serialize};
use specta::Type;

/// 悬浮指示位置：落盘值为 `snake_case`，未知值回落下方（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorPosition {
    /// 屏幕工作区上方
    Top,
    /// 屏幕工作区下方（默认）
    #[default]
    Bottom,
}

impl IndicatorPosition {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// 运行时缓存编码：0 上方 / 1 下方
    pub(in crate::cores::config) const fn as_u8(self) -> u8 {
        match self {
            Self::Top => 0,
            Self::Bottom => 1,
        }
    }

    /// 从缓存编码恢复；未知值回落下方
    pub(in crate::cores::config) const fn from_u8(value: u8) -> Self {
        if value == 0 { Self::Top } else { Self::Bottom }
    }

    /// 容错解析位置标签：未知或空标签一律回落下方
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "top" => Self::Top,
            _ => Self::default(),
        }
    }
}

/// 悬浮指示强调色：落盘值为 `snake_case`，未知值回落信号红（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorAccent {
    /// Signal Red：默认，与应用指示语义一致
    #[default]
    SignalRed,
    /// 琥珀
    Amber,
    /// 天蓝
    Sky,
    /// 翡翠
    Emerald,
    /// 紫罗兰
    Violet,
}

impl IndicatorAccent {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SignalRed => "signal_red",
            Self::Amber => "amber",
            Self::Sky => "sky",
            Self::Emerald => "emerald",
            Self::Violet => "violet",
        }
    }

    /// 运行时缓存编码
    pub(in crate::cores::config) const fn as_u8(self) -> u8 {
        match self {
            Self::SignalRed => 0,
            Self::Amber => 1,
            Self::Sky => 2,
            Self::Emerald => 3,
            Self::Violet => 4,
        }
    }

    /// 从缓存编码恢复；未知值回落默认
    pub(in crate::cores::config) const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Amber,
            2 => Self::Sky,
            3 => Self::Emerald,
            4 => Self::Violet,
            _ => Self::SignalRed,
        }
    }

    /// 容错解析强调色标签：未知或空标签一律回落信号红
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "amber" => Self::Amber,
            "sky" => Self::Sky,
            "emerald" => Self::Emerald,
            "violet" => Self::Violet,
            _ => Self::default(),
        }
    }
}

/// 悬浮指示圆角形态：落盘值为 `snake_case`，未知值回落胶囊（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorShape {
    /// 胶囊圆角（默认）
    #[default]
    Pill,
    /// 12px 圆角矩形
    Rounded,
    /// 直角矩形
    Square,
}

impl IndicatorShape {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pill => "pill",
            Self::Rounded => "rounded",
            Self::Square => "square",
        }
    }

    /// 运行时缓存编码
    pub(in crate::cores::config) const fn as_u8(self) -> u8 {
        match self {
            Self::Pill => 0,
            Self::Rounded => 1,
            Self::Square => 2,
        }
    }

    /// 从缓存编码恢复；未知值回落默认
    pub(in crate::cores::config) const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Rounded,
            2 => Self::Square,
            _ => Self::Pill,
        }
    }

    /// 容错解析圆角形态标签：未知或空标签一律回落胶囊
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "rounded" => Self::Rounded,
            "square" => Self::Square,
            _ => Self::default(),
        }
    }
}

/// 悬浮指示主题：落盘值为 `snake_case`，未知值回落深色（默认）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorTheme {
    /// 深色石墨底（默认），沿用固定 HUD 外观
    #[default]
    Dark,
    /// 浅色底，适合明亮桌面背景
    Light,
    /// 跟随系统深浅（前端按 `prefers-color-scheme` 解析）
    System,
}

impl IndicatorTheme {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    /// 运行时缓存编码
    pub(in crate::cores::config) const fn as_u8(self) -> u8 {
        match self {
            Self::Dark => 0,
            Self::Light => 1,
            Self::System => 2,
        }
    }

    /// 从缓存编码恢复；未知值回落默认
    pub(in crate::cores::config) const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Light,
            2 => Self::System,
            _ => Self::Dark,
        }
    }

    /// 容错解析主题标签：未知或空标签一律回落深色
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "light" => Self::Light,
            "system" => Self::System,
            _ => Self::default(),
        }
    }
}

/// 关闭窗口行为：落盘值为 `snake_case` 字符串，未知一律回落弹窗提示
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    #[default]
    Prompt,
    Exit,
    MinimizeToTray,
}

impl CloseBehavior {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::Exit => "exit",
            Self::MinimizeToTray => "minimize_to_tray",
        }
    }

    /// 容错解析关闭行为标签：未知或空标签一律回落弹窗提示
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "exit" => Self::Exit,
            "minimize_to_tray" => Self::MinimizeToTray,
            _ => Self::default(),
        }
    }
}

/// 识别语言：落盘值为 `snake_case` 字符串，未知值回落默认（中文）
///
/// 语义值在这里统一，各模型族的实际参数名由 `features::asr` 映射
/// （`SenseVoice` 用 `zh`、`FunASR` Nano 用 `中文`、`Qwen3-ASR` 用 `Chinese`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AsrLanguage {
    /// 跟随音频自动判定
    Auto,
    /// 统一按中文解码（不做翻译）
    #[default]
    Chinese,
}

impl AsrLanguage {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Chinese => "chinese",
        }
    }

    /// 容错解析识别语言标签：未知或空标签一律回落默认（中文）
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "auto" => Self::Auto,
            _ => Self::default(),
        }
    }
}

/// 服务模式：落盘值为 `snake_case` 字符串，未知值回落内部服务
///
/// 内部模式用应用内嵌的 `sherpa-onnx` 识别器；外部模式拉起用户指定的
/// `sherpa-onnx-offline-websocket-server` 进程并经本机回环转写（GPU 加速走这里）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceMode {
    /// 应用内嵌识别器：默认选项，开箱即用
    #[default]
    Internal,
    /// 用户本机的外部服务进程：需另配程序路径与端口
    External,
}

impl ServiceMode {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Internal => "internal",
            Self::External => "external",
        }
    }

    /// 容错解析服务模式标签：未知或空标签一律回落内部服务
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "external" => Self::External,
            _ => Self::default(),
        }
    }
}

/// 外部服务的推理后端：落盘值为小写字符串，未知值回落 CPU
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceProvider {
    /// CPU 推理：默认选项，全平台可用
    #[default]
    Cpu,
    /// NVIDIA CUDA 推理：需外部服务程序自带 CUDA 支持
    Cuda,
    /// Apple `CoreML` 推理：仅 macOS 有效
    Coreml,
}

impl ServiceProvider {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Cuda => "cuda",
            Self::Coreml => "coreml",
        }
    }

    /// 容错解析推理后端标签：未知或空标签一律回落 CPU
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "cuda" => Self::Cuda,
            "coreml" => Self::Coreml,
            _ => Self::default(),
        }
    }
}

/// 快捷键语音识别结果的输出方式：落盘值为 `snake_case` 字符串；
/// 缺键回落默认（粘贴），未知标签与非字符串一律回落写入剪贴板（脏值永不触发注入）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutOutput {
    /// 模拟输入法：Unicode 逐字注入（等价于 demo 的 `SendInput` 做法）
    Ime,
    /// 写入剪贴板：全平台可用
    Clipboard,
    /// 模拟粘贴：先写剪贴板再发粘贴键，默认选项
    #[default]
    Paste,
}

impl ShortcutOutput {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ime => "ime",
            Self::Clipboard => "clipboard",
            Self::Paste => "paste",
        }
    }

    /// 容错解析输出方式标签：未知一律回落写入剪贴板，不走默认（脏值永不触发注入）
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "ime" => Self::Ime,
            "paste" => Self::Paste,
            _ => Self::Clipboard,
        }
    }
}

/// 模拟粘贴快捷键组合：落盘值为 `snake_case` 字符串；
/// 缺键与脏值一律回落默认（`Ctrl+V`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PasteShortcut {
    /// `Ctrl+V`：默认选项
    #[default]
    CtrlV,
    /// `Ctrl+Shift+V`：部分应用的无格式粘贴
    CtrlShiftV,
}

impl PasteShortcut {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CtrlV => "ctrl_v",
            Self::CtrlShiftV => "ctrl_shift_v",
        }
    }

    /// 容错解析粘贴组合标签：未知一律回落默认
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "ctrl_shift_v" => Self::CtrlShiftV,
            _ => Self::default(),
        }
    }
}

/// 识别文本的数字呈现形式：落盘值为 `snake_case` 字符串；
/// 缺键、类型不符或未知标签一律回落不转换
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NumberConversion {
    /// 不做转换：默认选项，后处理跳过数字转换
    #[default]
    Off,
    /// 中文数字（含大小写）一律转阿拉伯数字
    Digits,
    /// 数字一律转中文小写（一二三…）
    ChineseLower,
    /// 数字一律转中文大写（壹贰叁…）
    ChineseUpper,
}

impl NumberConversion {
    /// 取对应的落盘标签，与 `serde` 值一致，前后端契约共用
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Digits => "digits",
            Self::ChineseLower => "chinese_lower",
            Self::ChineseUpper => "chinese_upper",
        }
    }

    /// 容错解析数字转换标签：未知或空标签一律回落不转换
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "digits" => Self::Digits,
            "chinese_lower" => Self::ChineseLower,
            "chinese_upper" => Self::ChineseUpper,
            _ => Self::default(),
        }
    }
}

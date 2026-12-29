//! 语音服务对外状态与转写结果类型。

/// 服务状态：启动中与运行中互斥，同一时刻只加载一个模型
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceState {
    /// 未加载任何模型
    Stopped,
    /// 正在加载模型（阻塞式加载，期间拒绝重复启动）
    Starting,
    /// 已加载，可接受转写
    Running,
}

/// 服务后端种类：状态快照用，前端据此渲染徽标
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceBackendKind {
    /// 应用内嵌识别器
    Internal,
    /// 用户本机的外部服务进程
    External,
}

/// 服务状态快照：前端据此渲染徽标与按钮可用性
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ServiceStatus {
    /// 当前状态
    pub state: ServiceState,
    /// 已加载（或正在加载）的模型 id
    pub model_id: Option<String>,
    /// 已加载模型的展示名
    pub display_name: Option<String>,
    /// 模型加载耗时毫秒（仅运行中有效）
    pub load_ms: Option<u32>,
    /// 当前后端；停止态回落内部服务，仅展示用
    pub backend: ServiceBackendKind,
}

/// 文件转写结果：文本 + 音频时长 + 推理耗时 + 后处理替换片段，前端直接回显
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct TranscribeResult {
    /// 识别文本（空音频或静音时为空字符串，不算失败；已剥句末标点，与投递文本一致）
    pub text: String,
    /// 音频时长秒
    pub audio_sec: f64,
    /// 推理耗时毫秒
    pub infer_ms: u32,
    /// 词库替换展示片段：无替换时为空；数字转换追加同式片段（`Unchanged` 区内）
    pub segments: Vec<crate::features::lexicon::TextSegment>,
}

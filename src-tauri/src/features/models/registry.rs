//! 模型注册表：分类、规格、静态清单与按 id 查找。

use serde::{Deserialize, Serialize};
use specta::Type;

/// 模型下载进度事件名：前后端以此字符串会合，改名需两端同步
/// （前端 `libs/hooks/models.svelte.ts` 的 `PROGRESS_EVENT` 持有同一字面量，
/// `progress_event_name_is_stable` 测试锁定取值，改名时两处同改）
pub const MODEL_DOWNLOAD_PROGRESS_EVENT: &str = "model-download-progress";

/// 模型包在应用数据目录下的根目录名：`<app_data>/models/<分类>/<包目录>/`
pub const MODELS_DIR_NAME: &str = "models";

/// GitHub 模型发布页：清单内各模型的 `page_url` 均指向此处
pub const RELEASE_PAGE_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models";

/// 发布包下载地址前缀：`<前缀><tarball>` 即直链；`reqwest` 跟随跳转到对象存储
pub const RELEASE_DOWNLOAD_BASE_URL: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/";

/// 模型分类：同时是 `models/` 下的一级目录名
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModelCategory {
    /// `FunASR Nano` 系：`funasr-nano`
    FunasrNano,
    /// `Qwen3-ASR` 系：`qwen3-asr`
    Qwen3Asr,
    /// `SenseVoice` 系：`sense-voice`
    SenseVoice,
}

impl ModelCategory {
    /// 分类目录名：落盘路径与前端分组共用，改名即视为迁移存量
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::FunasrNano => "funasr-nano",
            Self::Qwen3Asr => "qwen3-asr",
            Self::SenseVoice => "sense-voice",
        }
    }
}

/// 模型在本机的就绪状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModelStatus {
    /// 目标目录无任何必需文件
    Missing,
    /// 部分必需文件缺失或大小不符
    Partial,
    /// 全部必需文件齐全且大小一致
    Ready,
    /// 后端正在下载或解压
    Downloading,
}

/// 下载阶段：事件载荷据此切换前端展示（进度条 vs 解压中）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DownloadPhase {
    /// 拉取压缩包：`downloaded`/`total` 为字节数
    Download,
    /// 解压中：`total` 为空，`current` 为当前文件名
    Extract,
}

/// 校验清单里的单个必需文件：路径相对包顶层目录
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequiredFile {
    /// 相对包顶层目录的路径，如 `tokenizer/vocab.json`
    pub path: &'static str,
    /// 期望字节数（发布包内实测值）
    pub size: u64,
}

/// 模型文件校验口径：精确字节仅适用于官方原包，手工放置走存在性校验
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerifyMode {
    /// 逐文件比对字节数（官方 tarball 解压布局）
    #[default]
    ExactSize,
    /// 只验文件存在且为普通文件，不比对字节数（用户手工放置）
    PresenceOnly,
}

/// 模型静态规格：V1 只收录 int8 三款，加新版只加条目不动结构
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    /// 全局唯一 id，前端下载态键与事件载荷共用
    pub id: &'static str,
    /// 所属分类
    pub category: ModelCategory,
    /// 展示名
    pub display_name: &'static str,
    /// 发布包文件名；手工模型无发布包，留空
    pub tarball: &'static str,
    /// 包内顶层目录名（解压后原名保留，手动放置零改名）
    pub dir_name: &'static str,
    /// 压缩包字节数（发布页实测，供前端展示总量）；手工模型为 0，前端不展示体积
    pub tarball_bytes: u64,
    /// 校验口径：手工模型只验存在
    pub verify: VerifyMode,
    /// 是否手工放置：无下载直链，用户自行放文件到目录后点校验
    pub manual: bool,
    /// 识别器模型文件名（仅 `SenseVoice` 生效：int8 包为 `model.int8.onnx`，全精度包为 `model.onnx`）
    pub model_file: &'static str,
    /// 是否启用逆文本正则化（仅 `SenseVoice` 生效：2025 粤语微调版不支持）
    pub use_itn: bool,
    /// 是否为 `SenseVoice` 粤语增强款：强制中文时用 `yue` 而非 `zh`
    pub sense_voice_cantonese: bool,
    /// `FunASR Nano` 编码器适配器文件名（仅 `FunasrNano` 生效）
    pub funasr_encoder_adaptor: &'static str,
    /// `FunASR Nano` 嵌入文件名（仅 `FunasrNano` 生效）
    pub funasr_embedding: &'static str,
    /// `FunASR Nano` 大模型文件名（仅 `FunasrNano` 生效：int8/fp16/全精度各不同）
    pub funasr_llm: &'static str,
    /// 运行时必需文件清单（校验与就绪判定的唯一依据）
    pub files: &'static [RequiredFile],
}

impl ModelSpec {
    /// 发布包直链：`<前缀><tarball>`
    pub fn download_url(&self) -> String {
        format!("{RELEASE_DOWNLOAD_BASE_URL}{}", self.tarball)
    }
}

/// 内置模型清单：`id` 必须全局唯一（`registry_ids_are_unique` 测试拦截重复）
pub const MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: "funasr-nano-int8",
        category: ModelCategory::FunasrNano,
        display_name: "FunASR Nano int8",
        tarball: "sherpa-onnx-funasr-nano-int8-2025-12-30.tar.bz2",
        dir_name: "sherpa-onnx-funasr-nano-int8-2025-12-30",
        tarball_bytes: 841_730_611,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "",
        use_itn: false,
        sense_voice_cantonese: false,
        funasr_encoder_adaptor: "encoder_adaptor.int8.onnx",
        funasr_embedding: "embedding.int8.onnx",
        funasr_llm: "llm.int8.onnx",
        files: &[
            RequiredFile {
                path: "encoder_adaptor.int8.onnx",
                size: 238_277_200,
            },
            RequiredFile {
                path: "embedding.int8.onnx",
                size: 155_583_106,
            },
            RequiredFile {
                path: "llm.int8.onnx",
                size: 600_339_316,
            },
            RequiredFile {
                path: "Qwen3-0.6B/merges.txt",
                size: 1_671_853,
            },
            RequiredFile {
                path: "Qwen3-0.6B/tokenizer.json",
                size: 11_422_654,
            },
            RequiredFile {
                path: "Qwen3-0.6B/vocab.json",
                size: 2_776_833,
            },
        ],
    },
    ModelSpec {
        id: "funasr-nano-fp16",
        category: ModelCategory::FunasrNano,
        display_name: "FunASR Nano fp16",
        tarball: "sherpa-onnx-funasr-nano-fp16-2025-12-30.tar.bz2",
        dir_name: "sherpa-onnx-funasr-nano-fp16-2025-12-30",
        tarball_bytes: 1_030_076_153,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "",
        use_itn: false,
        sense_voice_cantonese: false,
        funasr_encoder_adaptor: "encoder_adaptor.int8.onnx",
        funasr_embedding: "embedding.int8.onnx",
        funasr_llm: "llm.fp16.onnx",
        files: &[
            RequiredFile {
                path: "encoder_adaptor.int8.onnx",
                size: 237_792_748,
            },
            RequiredFile {
                path: "embedding.int8.onnx",
                size: 155_584_380,
            },
            RequiredFile {
                path: "llm.fp16.onnx",
                size: 1_192_981_814,
            },
            RequiredFile {
                path: "Qwen3-0.6B/merges.txt",
                size: 1_671_853,
            },
            RequiredFile {
                path: "Qwen3-0.6B/tokenizer.json",
                size: 11_422_654,
            },
            RequiredFile {
                path: "Qwen3-0.6B/vocab.json",
                size: 2_776_833,
            },
        ],
    },
    ModelSpec {
        id: "funasr-nano-fp32",
        category: ModelCategory::FunasrNano,
        display_name: "FunASR Nano fp32",
        tarball: "sherpa-onnx-funasr-nano-2025-12-30.tar.bz2",
        dir_name: "sherpa-onnx-funasr-nano-2025-12-30",
        tarball_bytes: 1_317_656_544,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "",
        use_itn: false,
        sense_voice_cantonese: false,
        funasr_encoder_adaptor: "encoder_adaptor.onnx",
        funasr_embedding: "embedding.onnx",
        funasr_llm: "llm.fp32.onnx",
        files: &[
            RequiredFile {
                path: "encoder_adaptor.onnx",
                size: 930_411_625,
            },
            RequiredFile {
                path: "embedding.onnx",
                size: 622_331_615,
            },
            RequiredFile {
                path: "llm.fp32.onnx",
                size: 1_034_258,
            },
            RequiredFile {
                path: "llm.fp32.data",
                size: 2_384_171_008,
            },
            RequiredFile {
                path: "Qwen3-0.6B/merges.txt",
                size: 1_671_853,
            },
            RequiredFile {
                path: "Qwen3-0.6B/tokenizer.json",
                size: 11_422_654,
            },
            RequiredFile {
                path: "Qwen3-0.6B/vocab.json",
                size: 2_776_833,
            },
        ],
    },
    ModelSpec {
        id: "qwen3-0.6b-int8",
        category: ModelCategory::Qwen3Asr,
        display_name: "Qwen3-ASR 0.6B int8",
        tarball: "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25.tar.bz2",
        dir_name: "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25",
        tarball_bytes: 878_702_423,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "",
        use_itn: false,
        sense_voice_cantonese: false,
        funasr_encoder_adaptor: "",
        funasr_embedding: "",
        funasr_llm: "",
        files: &[
            RequiredFile {
                path: "conv_frontend.onnx",
                size: 44_148_281,
            },
            RequiredFile {
                path: "encoder.int8.onnx",
                size: 182_491_662,
            },
            RequiredFile {
                path: "decoder.int8.onnx",
                size: 755_914_231,
            },
            RequiredFile {
                path: "tokenizer/merges.txt",
                size: 1_671_853,
            },
            RequiredFile {
                path: "tokenizer/tokenizer_config.json",
                size: 12_487,
            },
            RequiredFile {
                path: "tokenizer/vocab.json",
                size: 2_776_833,
            },
        ],
    },
    ModelSpec {
        id: "qwen3-1.7b-int8",
        category: ModelCategory::Qwen3Asr,
        display_name: "Qwen3-ASR 1.7B int8",
        tarball: "",
        dir_name: "sherpa-onnx-qwen3-asr-1.7B-int8",
        tarball_bytes: 0,
        verify: VerifyMode::PresenceOnly,
        manual: true,
        model_file: "",
        use_itn: false,
        sense_voice_cantonese: false,
        funasr_encoder_adaptor: "",
        funasr_embedding: "",
        funasr_llm: "",
        files: &[
            RequiredFile {
                path: "conv_frontend.onnx",
                size: 48_080_441,
            },
            RequiredFile {
                path: "encoder.int8.onnx",
                size: 314_222_162,
            },
            RequiredFile {
                path: "decoder.int8.onnx",
                size: 2_037_458_645,
            },
            RequiredFile {
                path: "tokenizer/merges.txt",
                size: 1_671_853,
            },
            RequiredFile {
                path: "tokenizer/tokenizer_config.json",
                size: 12_487,
            },
            RequiredFile {
                path: "tokenizer/vocab.json",
                size: 2_776_833,
            },
        ],
    },
    ModelSpec {
        id: "sense-voice-int8",
        category: ModelCategory::SenseVoice,
        display_name: "SenseVoice int8",
        tarball: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2",
        dir_name: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17",
        tarball_bytes: 163_002_883,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "model.int8.onnx",
        use_itn: true,
        sense_voice_cantonese: false,
        funasr_encoder_adaptor: "",
        funasr_embedding: "",
        funasr_llm: "",
        files: &[
            RequiredFile {
                path: "model.int8.onnx",
                size: 239_233_841,
            },
            RequiredFile {
                path: "tokens.txt",
                size: 315_894,
            },
        ],
    },
    ModelSpec {
        id: "sense-voice-yue-int8",
        category: ModelCategory::SenseVoice,
        display_name: "SenseVoice int8 · 粤语增强",
        tarball: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09.tar.bz2",
        dir_name: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09",
        tarball_bytes: 165_783_878,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "model.int8.onnx",
        use_itn: false,
        sense_voice_cantonese: true,
        funasr_encoder_adaptor: "",
        funasr_embedding: "",
        funasr_llm: "",
        files: &[
            RequiredFile {
                path: "model.int8.onnx",
                size: 237_115_547,
            },
            RequiredFile {
                path: "tokens.txt",
                size: 315_894,
            },
        ],
    },
    ModelSpec {
        id: "sense-voice-fp32",
        category: ModelCategory::SenseVoice,
        display_name: "SenseVoice fp32",
        tarball: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17.tar.bz2",
        dir_name: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17",
        tarball_bytes: 1_047_870_769,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "model.onnx",
        use_itn: true,
        sense_voice_cantonese: false,
        funasr_encoder_adaptor: "",
        funasr_embedding: "",
        funasr_llm: "",
        files: &[
            RequiredFile {
                path: "model.onnx",
                size: 937_617_178,
            },
            RequiredFile {
                path: "tokens.txt",
                size: 315_894,
            },
        ],
    },
    ModelSpec {
        id: "sense-voice-yue-fp32",
        category: ModelCategory::SenseVoice,
        display_name: "SenseVoice fp32 · 粤语增强",
        tarball: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2025-09-09.tar.bz2",
        dir_name: "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2025-09-09",
        tarball_bytes: 886_547_748,
        verify: VerifyMode::ExactSize,
        manual: false,
        model_file: "model.onnx",
        use_itn: false,
        sense_voice_cantonese: true,
        funasr_encoder_adaptor: "",
        funasr_embedding: "",
        funasr_llm: "",
        files: &[
            RequiredFile {
                path: "model.onnx",
                size: 929_211_046,
            },
            RequiredFile {
                path: "tokens.txt",
                size: 315_894,
            },
        ],
    },
];

/// 按 id 取规格；未知 id 返回 `None`（命令层转错误，前端提示）
pub fn find_spec(id: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|spec| spec.id == id)
}

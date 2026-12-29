//! 内嵌识别器：语言映射、配置组装、线程数与阻塞解码。

use crate::cores::config::AsrLanguage;

use super::types::TranscribeResult;

/// `SenseVoice` 的语言码：自动跟随音频；强制中文时标准款用 `zh`、粤语增强款保留 `yue`
pub const fn sense_voice_language(
    spec: &crate::features::models::ModelSpec,
    language: AsrLanguage,
) -> &'static str {
    match (language, spec.sense_voice_cantonese) {
        (AsrLanguage::Auto, _) => "auto",
        (AsrLanguage::Chinese, true) => "yue",
        (AsrLanguage::Chinese, false) => "zh",
    }
}

/// `FunASR` Nano 的语言提示：拼进用户提示词“语音转写成{language}”；
/// 自动模式不指定语言，保持上游默认“语音转写：”
pub const fn funasr_nano_language(language: AsrLanguage) -> Option<&'static str> {
    match language {
        AsrLanguage::Auto => None,
        AsrLanguage::Chinese => Some("中文"),
    }
}

/// `Qwen3-ASR` 的语言约束：只能按 stream 设置，值是英文语言名（不是 `zh`）
pub const fn qwen3_stream_language(language: AsrLanguage) -> Option<&'static str> {
    match language {
        AsrLanguage::Auto => None,
        AsrLanguage::Chinese => Some("Chinese"),
    }
}

/// 按模型族取 stream 级语言：仅 `Qwen3-ASR` 需要，其余模型族由识别器配置承载
pub const fn stream_language_for(
    category: crate::features::models::ModelCategory,
    language: AsrLanguage,
) -> Option<&'static str> {
    match category {
        crate::features::models::ModelCategory::Qwen3Asr => qwen3_stream_language(language),
        crate::features::models::ModelCategory::FunasrNano
        | crate::features::models::ModelCategory::SenseVoice => None,
    }
}

/// 按分类组装识别器配置：文件路径全部派生自模型目录，不手写绝对路径；
///
/// `SenseVoice` 的模型文件与逆文本正则化按 `ModelSpec` 取值（int8/全精度与标点支持因包而异）。
/// `SenseVoice` / `FunASR` Nano 的语言在加载时定格（Qwen3 走按 stream 约束，见 `transcribe_blocking`）。
/// qwen3 的生成长度取 256（默认 128 会截断长音频，1024 则短音频拖尾时跑满约 7 秒）：
/// 覆盖约 30 秒中文语音，超长音频会被截断（已知取舍，与外部服务一致）。
pub fn build_recognizer_config(
    spec: &'static crate::features::models::ModelSpec,
    dir: &std::path::Path,
    language: AsrLanguage,
) -> sherpa_onnx::OfflineRecognizerConfig {
    use sherpa_onnx::{
        OfflineFunASRNanoModelConfig, OfflineQwen3ASRModelConfig, OfflineRecognizerConfig,
        OfflineSenseVoiceModelConfig,
    };

    let file = |name: &str| Some(dir.join(name).to_string_lossy().into_owned());
    let mut config = OfflineRecognizerConfig::default();
    config.model_config.num_threads = num_cpus();
    config.model_config.debug = false;
    config.decoding_method = Some("greedy_search".to_string());
    match spec.category {
        crate::features::models::ModelCategory::FunasrNano => {
            config.model_config.funasr_nano = OfflineFunASRNanoModelConfig {
                encoder_adaptor: file(spec.funasr_encoder_adaptor),
                embedding: file(spec.funasr_embedding),
                llm: file(spec.funasr_llm),
                tokenizer: file("Qwen3-0.6B"),
                // Rust binding 的默认值是 0/1.0/1.0/0，与 C++ 侧默认不一致：
                // 不显式写死会变成随机采样，输出容易跑偏、语言漂移
                max_new_tokens: 512,
                temperature: 1e-6,
                top_p: 0.8,
                seed: 42,
                language: funasr_nano_language(language).map(str::to_owned),
                itn: 1,
                ..Default::default()
            };
        }
        crate::features::models::ModelCategory::Qwen3Asr => {
            config.model_config.qwen3_asr = OfflineQwen3ASRModelConfig {
                conv_frontend: file("conv_frontend.onnx"),
                encoder: file("encoder.int8.onnx"),
                decoder: file("decoder.int8.onnx"),
                tokenizer: file("tokenizer"),
                max_total_len: 8192,
                max_new_tokens: 256,
                ..Default::default()
            };
        }
        crate::features::models::ModelCategory::SenseVoice => {
            config.model_config.sense_voice = OfflineSenseVoiceModelConfig {
                model: file(spec.model_file),
                language: Some(sense_voice_language(spec, language).to_owned()),
                use_itn: spec.use_itn,
            };
            config.model_config.tokens = file("tokens.txt");
        }
    }
    config
}

/// 推理线程数：全核减一，给录音回调与界面留一个核；单核机回落 1
pub fn num_cpus() -> i32 {
    std::thread::available_parallelism()
        .ok()
        .and_then(|count| i32::try_from(count.get()).ok())
        .filter(|count| *count > 0)
        .map_or(1, |count| count.saturating_sub(1).max(1))
}

/// 转写实现（阻塞）：读 wav → 解码 → 取文本；空结果按空字符串返回，不算失败
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn transcribe_blocking(
    recognizer: &sherpa_onnx::OfflineRecognizer,
    path: &std::path::Path,
    stream_language: Option<&str>,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;

    let wave =
        sherpa_onnx::Wave::read(&path.to_string_lossy()).context("failed to read wav file")?;
    // 音频时长只用于展示，超长音频的尾数精度可接受
    #[allow(clippy::cast_precision_loss)]
    let audio_sec = wave.samples().len() as f64 / f64::from(wave.sample_rate());
    let stream = recognizer.create_stream();
    // Qwen3-ASR 的语言只能按 stream 传入；其他模型族此值为 `None`，不碰 stream 选项
    if let Some(language) = stream_language {
        stream.set_option("language", language);
    }
    let started = std::time::Instant::now();
    stream.accept_waveform(wave.sample_rate(), wave.samples());
    recognizer.decode(&stream);
    let infer_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let text = stream
        .get_result()
        .map_or_default(|result| result.text.trim().to_owned());
    Ok(TranscribeResult {
        text,
        audio_sec: (audio_sec * 100.0).round() / 100.0,
        infer_ms: u32::try_from(infer_ms).unwrap_or(u32::MAX),
        segments: Vec::new(),
    })
}

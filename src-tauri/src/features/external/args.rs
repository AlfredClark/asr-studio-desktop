//! 外部服务启动参数组装：文件路径全部派生自模型目录，不手写绝对路径。
//!
//! `--model-type` 故意不传：三族都不在服务端的可选值里，传未知值反而导致模型加载两次。
//! 语言映射复用内嵌识别器的同一口径（`sense-voice` 用 `zh`/`yue`，`FunASR` 用中文提示词）。
//! `Qwen3-ASR` 的语言只能按内嵌 `stream` 设置，服务端无对应启动参数，走服务端默认。

/// `FunASR Nano` 采样参数：与内嵌识别器配置（`asr::build_recognizer_config`）同值，
///
/// 两边走同一组超参，内外模式输出口径一致
const FUNASR_MAX_NEW_TOKENS: u32 = 512;
/// `FunASR Nano` 采样温度：与内嵌配置同值
const FUNASR_TEMPERATURE: &str = "1e-06";
/// `FunASR Nano` 采样 `top-p`：与内嵌配置同值
const FUNASR_TOP_P: &str = "0.8";
/// `FunASR Nano` 随机种子：与内嵌配置同值
const FUNASR_SEED: u32 = 42;
/// `Qwen3-ASR` 生成长度：短音频不及时吐 EOS 会拖出上千 token
/// （1.7B 在 4070 上约 7 秒），256 覆盖约 30 秒中文语音（远超语音指令与测试录制
/// 的典型长度），把最坏情况收敛到约 2 秒；超长音频会被截断（已知取舍）。
/// 服务端默认 128 更激进，内嵌与外部保持一致。
const QWEN3_MAX_NEW_TOKENS: u32 = 256;
/// `Qwen3-ASR` 总长度上限：与内嵌配置同值（服务端默认 512 不够用）
const QWEN3_MAX_TOTAL_LEN: u32 = 8192;
/// `Qwen3-ASR` 采样温度：显式传入，免受服务端默认值漂移影响
const QWEN3_TEMPERATURE: &str = "1e-06";
/// `Qwen3-ASR` 采样 `top-p`：显式传入，免受服务端默认值漂移影响
const QWEN3_TOP_P: &str = "0.8";
/// `Qwen3-ASR` 随机种子：显式传入，免受服务端默认值漂移影响
const QWEN3_SEED: u32 = 42;

/// 解析生效线程数：配置 `0` 表示自动（跟随内部模式的核数减一），其余原样生效
pub fn resolve_threads(configured: u32) -> i32 {
    if configured == 0 {
        return crate::features::asr::num_cpus();
    }
    i32::try_from(configured).unwrap_or(1)
}

/// 组装服务端启动参数：文件路径全部派生自模型目录，不手写绝对路径；
///
/// `--model-type` 故意不传：三族都不在服务端的可选值里，传未知值反而导致模型加载两次。
/// 语言映射复用内嵌识别器的同一口径（`sense-voice` 用 `zh`/`yue`，`FunASR` 用中文提示词）。
/// `Qwen3-ASR` 的语言只能按内嵌 `stream` 设置，服务端无对应启动参数，走服务端默认。
pub fn build_server_args(
    spec: &'static crate::features::models::ModelSpec,
    dir: &std::path::Path,
    language: crate::cores::config::AsrLanguage,
    threads: i32,
    provider: crate::cores::config::ServiceProvider,
    port: u16,
    log_file: &std::path::Path,
) -> Vec<String> {
    use crate::features::models::ModelCategory;

    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let mut args = vec![
        format!("--port={port}"),
        format!("--num-work-threads={threads}"),
        format!("--provider={}", provider.as_str()),
        "--decoding-method=greedy_search".to_owned(),
        format!("--log-file={}", log_file.to_string_lossy()),
    ];
    match spec.category {
        ModelCategory::FunasrNano => {
            push_funasr_args(&mut args, spec, &file, language);
        }
        ModelCategory::Qwen3Asr => {
            push_qwen3_args(&mut args, &file);
        }
        ModelCategory::SenseVoice => {
            push_sense_voice_args(&mut args, spec, &file, language);
        }
    }
    args
}

/// `FunASR Nano` 族参数：编码器适配器 / 嵌入 / 大模型 / 分词器目录 + 与内嵌一致的采样参数
fn push_funasr_args(
    args: &mut Vec<String>,
    spec: &'static crate::features::models::ModelSpec,
    file: &dyn Fn(&str) -> String,
    language: crate::cores::config::AsrLanguage,
) {
    args.push(format!(
        "--funasr-nano-encoder-adaptor={}",
        file(spec.funasr_encoder_adaptor)
    ));
    args.push(format!(
        "--funasr-nano-embedding={}",
        file(spec.funasr_embedding)
    ));
    args.push(format!("--funasr-nano-llm={}", file(spec.funasr_llm)));
    args.push(format!("--funasr-nano-tokenizer={}", file("Qwen3-0.6B")));
    args.push(format!(
        "--funasr-nano-max-new-tokens={FUNASR_MAX_NEW_TOKENS}"
    ));
    args.push(format!("--funasr-nano-temperature={FUNASR_TEMPERATURE}"));
    args.push(format!("--funasr-nano-top-p={FUNASR_TOP_P}"));
    args.push(format!("--funasr-nano-seed={FUNASR_SEED}"));
    args.push("--funasr-nano-itn=true".to_owned());
    if let Some(prompt_language) = crate::features::asr::funasr_nano_language(language) {
        args.push(format!("--funasr-nano-language={prompt_language}"));
    }
}

/// `Qwen3-ASR` 族参数：卷积前端 / 编码器 / 解码器 / 分词器目录 + 放大的生成长度
fn push_qwen3_args(args: &mut Vec<String>, file: &dyn Fn(&str) -> String) {
    args.push(format!(
        "--qwen3-asr-conv-frontend={}",
        file("conv_frontend.onnx")
    ));
    args.push(format!("--qwen3-asr-encoder={}", file("encoder.int8.onnx")));
    args.push(format!("--qwen3-asr-decoder={}", file("decoder.int8.onnx")));
    args.push(format!("--qwen3-asr-tokenizer={}", file("tokenizer")));
    args.push(format!("--qwen3-asr-max-new-tokens={QWEN3_MAX_NEW_TOKENS}"));
    args.push(format!("--qwen3-asr-max-total-len={QWEN3_MAX_TOTAL_LEN}"));
    args.push(format!("--qwen3-asr-temperature={QWEN3_TEMPERATURE}"));
    args.push(format!("--qwen3-asr-top-p={QWEN3_TOP_P}"));
    args.push(format!("--qwen3-asr-seed={QWEN3_SEED}"));
}

/// `SenseVoice` 族参数：模型文件 / tokens / 语言 / 逆文本正则化开关
fn push_sense_voice_args(
    args: &mut Vec<String>,
    spec: &'static crate::features::models::ModelSpec,
    file: &dyn Fn(&str) -> String,
    language: crate::cores::config::AsrLanguage,
) {
    args.push(format!("--sense-voice-model={}", file(spec.model_file)));
    args.push(format!(
        "--sense-voice-language={}",
        crate::features::asr::sense_voice_language(spec, language)
    ));
    args.push(format!("--sense-voice-use-itn={}", spec.use_itn));
    args.push(format!("--tokens={}", file("tokens.txt")));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::models::ModelCategory;

    /// 取清单里现成的规格，避免手造 `'static` 引用
    fn spec_of(id: &str) -> &'static crate::features::models::ModelSpec {
        crate::features::models::find_spec(id).expect("registry spec exists")
    }

    #[test]
    fn threads_zero_follows_cpu_count() {
        assert!(resolve_threads(0) > 0);
        assert_eq!(resolve_threads(4), 4);
    }

    #[test]
    fn funasr_args_cover_model_files() {
        let dir = std::path::Path::new("/models/funasr");
        let args = build_server_args(
            spec_of("funasr-nano-int8"),
            dir,
            crate::cores::config::AsrLanguage::Chinese,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        assert!(has("--port=6006"));
        assert!(has("--num-work-threads=3"));
        assert!(has("--provider=cpu"));
        assert!(has("--decoding-method=greedy_search"));
        assert!(has("--log-file=/logs/server.log"));
        assert!(has(
            "--funasr-nano-encoder-adaptor=/models/funasr/encoder_adaptor.int8.onnx"
        ));
        assert!(has(
            "--funasr-nano-embedding=/models/funasr/embedding.int8.onnx"
        ));
        assert!(has("--funasr-nano-llm=/models/funasr/llm.int8.onnx"));
        assert!(has("--funasr-nano-tokenizer=/models/funasr/Qwen3-0.6B"));
        assert!(has("--funasr-nano-language=中文"));
        assert!(!args.iter().any(|arg| arg.starts_with("--model-type")));
    }

    #[test]
    fn funasr_auto_language_omits_prompt_flag() {
        let args = build_server_args(
            spec_of("funasr-nano-int8"),
            std::path::Path::new("/models/funasr"),
            crate::cores::config::AsrLanguage::Auto,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        assert!(
            !args
                .iter()
                .any(|arg| arg.starts_with("--funasr-nano-language"))
        );
    }

    #[test]
    fn qwen3_args_bound_generation_length() {
        let args = build_server_args(
            spec_of("qwen3-1.7b-int8"),
            std::path::Path::new("/models/qwen3"),
            crate::cores::config::AsrLanguage::Chinese,
            2,
            crate::cores::config::ServiceProvider::Cuda,
            7006,
            std::path::Path::new("/logs/server.log"),
        );
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        assert!(has("--provider=cuda"));
        assert!(has("--qwen3-asr-encoder=/models/qwen3/encoder.int8.onnx"));
        assert!(has("--qwen3-asr-decoder=/models/qwen3/decoder.int8.onnx"));
        assert!(has(
            "--qwen3-asr-conv-frontend=/models/qwen3/conv_frontend.onnx"
        ));
        assert!(has("--qwen3-asr-tokenizer=/models/qwen3/tokenizer"));
        assert!(has("--qwen3-asr-max-new-tokens=256"));
        assert!(has("--qwen3-asr-max-total-len=8192"));
    }

    #[test]
    fn sense_voice_args_follow_spec_and_language() {
        let cantonese = build_server_args(
            spec_of("sense-voice-yue-int8"),
            std::path::Path::new("/models/sense"),
            crate::cores::config::AsrLanguage::Chinese,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        let has = |flag: &str| cantonese.iter().any(|arg| arg == flag);
        assert!(has("--sense-voice-model=/models/sense/model.int8.onnx"));
        assert!(has("--sense-voice-language=yue"));
        assert!(has("--tokens=/models/sense/tokens.txt"));

        let auto = build_server_args(
            spec_of("sense-voice-int8"),
            std::path::Path::new("/models/sense"),
            crate::cores::config::AsrLanguage::Auto,
            3,
            crate::cores::config::ServiceProvider::Cpu,
            6006,
            std::path::Path::new("/logs/server.log"),
        );
        assert!(auto.iter().any(|arg| arg == "--sense-voice-language=auto"));
        assert!(auto.iter().any(|arg| arg == "--sense-voice-use-itn=true"));
    }

    #[test]
    fn category_coverage_is_total() {
        // 新增模型族必须同步补参数映射，缺 arm 直接编译失败
        for category in [
            ModelCategory::FunasrNano,
            ModelCategory::Qwen3Asr,
            ModelCategory::SenseVoice,
        ] {
            let id = match category {
                ModelCategory::FunasrNano => "funasr-nano-int8",
                ModelCategory::Qwen3Asr => "qwen3-1.7b-int8",
                ModelCategory::SenseVoice => "sense-voice-int8",
            };
            let args = build_server_args(
                spec_of(id),
                std::path::Path::new("/models/x"),
                crate::cores::config::AsrLanguage::Chinese,
                1,
                crate::cores::config::ServiceProvider::Coreml,
                6006,
                std::path::Path::new("/logs/server.log"),
            );
            assert!(args.iter().any(|arg| arg == "--provider=coreml"));
        }
    }
}

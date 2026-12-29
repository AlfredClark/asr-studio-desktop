use super::lifecycle::*;
use super::recognizer::*;
use super::state::*;
use super::transcribe::*;
use super::types::*;
use super::*;
use crate::cores::config::{AsrLanguage, NumberConversion};

#[test]
fn status_defaults_to_stopped() {
    // 全局单例被其他用例污染时跳过：状态只读不断言运行态
    let current = status();
    if current.state == ServiceState::Stopped {
        assert_eq!(current.model_id, None);
        assert_eq!(current.display_name, None);
    }
}

#[test]
fn transcribe_busy_message_is_stable() {
    // 前端 `isTranscribeBusyFailure` 硬编码同一字面量，改名需两端同步
    assert_eq!(TRANSCRIBE_BUSY_MESSAGE, "transcription already in progress");
    assert_eq!(SERVICE_STARTING_MESSAGE, "service is starting, please wait");
    assert_eq!(TRANSCRIBE_CANCELLED_MESSAGE, "transcription cancelled");
}

#[test]
fn generation_ids_increase_monotonically() {
    assert!(next_generation() < next_generation());
}

#[test]
fn take_decode_slot_rejects_stopped_service() {
    // 全局单例被其他用例污染（运行中）时跳过：取出会真的占住解码位
    if status().state != ServiceState::Stopped {
        return;
    }
    let Err(err) = take_decode_slot() else {
        panic!("stopped service must refuse take")
    };
    assert!(format!("{err:#}").contains("service is not running"));
    // 拒绝路径不碰槽位：快照仍为停止态
    assert_eq!(status().state, ServiceState::Stopped);
}

#[test]
fn clear_placeholder_ignores_empty_slot() {
    if status().state != ServiceState::Stopped {
        return;
    }
    // 空槽清占位必须是空操作：不 panic、不改变停止态
    clear_placeholder(u64::MAX);
    assert_eq!(status().state, ServiceState::Stopped);
}

#[test]
fn num_cpus_is_positive() {
    assert!(num_cpus() >= 1);
}

#[test]
fn language_hints_map_per_model_family() {
    use crate::features::models::{ModelCategory, find_spec};

    let sense = find_spec("sense-voice-int8").expect("sense voice spec");
    assert_eq!(sense_voice_language(sense, AsrLanguage::Auto), "auto");
    assert_eq!(sense_voice_language(sense, AsrLanguage::Chinese), "zh");

    // 粤语增强款保留 yue，不强制普通话，避免识别质量下降
    let yue = find_spec("sense-voice-yue-int8").expect("yue spec");
    assert_eq!(sense_voice_language(yue, AsrLanguage::Chinese), "yue");

    assert_eq!(funasr_nano_language(AsrLanguage::Auto), None);
    assert_eq!(funasr_nano_language(AsrLanguage::Chinese), Some("中文"));
    assert_eq!(qwen3_stream_language(AsrLanguage::Auto), None);
    assert_eq!(qwen3_stream_language(AsrLanguage::Chinese), Some("Chinese"));
    assert_eq!(
        stream_language_for(ModelCategory::Qwen3Asr, AsrLanguage::Chinese),
        Some("Chinese")
    );
    assert_eq!(
        stream_language_for(ModelCategory::SenseVoice, AsrLanguage::Chinese),
        None
    );
}

#[test]
fn config_applies_chinese_hints() {
    use crate::features::models::find_spec;

    let dir = std::path::Path::new("/models");
    let sense = find_spec("sense-voice-int8").expect("sense voice spec");
    let sense = build_recognizer_config(sense, dir, AsrLanguage::Chinese);
    assert_eq!(
        sense.model_config.sense_voice.language.as_deref(),
        Some("zh")
    );

    let nano = find_spec("funasr-nano-int8").expect("funasr spec");
    let nano = build_recognizer_config(nano, dir, AsrLanguage::Chinese);
    assert_eq!(
        nano.model_config.funasr_nano.language.as_deref(),
        Some("中文")
    );
    assert_eq!(nano.model_config.funasr_nano.itn, 1);
    // Rust binding 默认 0/1.0/1.0/0，必须显式覆盖为贪心解码
    assert_eq!(nano.model_config.funasr_nano.max_new_tokens, 512);
    assert_eq!(nano.model_config.funasr_nano.temperature, 1e-6);
    assert_eq!(nano.model_config.funasr_nano.top_p, 0.8);
    assert_eq!(nano.model_config.funasr_nano.seed, 42);

    // 自动模式不指定语言，保持上游默认行为
    let auto = find_spec("funasr-nano-int8").expect("funasr spec");
    let auto = build_recognizer_config(auto, dir, AsrLanguage::Auto);
    assert_eq!(auto.model_config.funasr_nano.language, None);

    let qwen = find_spec("qwen3-0.6b-int8").expect("qwen3 spec");
    let qwen = build_recognizer_config(qwen, dir, AsrLanguage::Chinese);
    assert!(qwen.model_config.qwen3_asr.tokenizer.is_some());
}

#[test]
fn verbatim_prefix_strips_disk_and_unc() {
    assert_eq!(
        strip_verbatim_prefix_str(r"\\?\C:\AppData\records\a.wav"),
        r"C:\AppData\records\a.wav"
    );
    assert_eq!(
        strip_verbatim_prefix_str(r"\\?\UNC\pc\share\a.wav"),
        r"\\pc\share\a.wav"
    );
    assert_eq!(strip_verbatim_prefix_str("/tmp/a.wav"), "/tmp/a.wav");
}

#[test]
fn windows_within_ignores_prefix_and_case() {
    use std::path::Path;
    // 录制路径带 `\\?\` 前缀、根目录大小写不一致，仍算目录内
    assert!(within_dir_windows(
        Path::new(r"\\?\C:\Users\A\AppData\records\a.wav"),
        Path::new(r"c:\users\a\appdata"),
    ));
    // 前缀名相近但组件不同，不算目录内
    assert!(!within_dir_windows(
        Path::new(r"C:\AppDataEvil\a.wav"),
        Path::new(r"C:\AppData"),
    ));
    assert!(!within_dir_windows(
        Path::new(r"C:\Other\a.wav"),
        Path::new(r"C:\AppData"),
    ));
}

#[test]
fn within_dir_rejects_sibling_prefix() {
    use std::path::Path;
    assert!(is_within_dir(
        Path::new("/tmp/app/records/a.wav"),
        Path::new("/tmp/app"),
    ));
    assert!(!is_within_dir(
        Path::new("/tmp/app-evil/a.wav"),
        Path::new("/tmp/app"),
    ));
    assert!(!is_within_dir(
        Path::new("/tmp/other/a.wav"),
        Path::new("/tmp/app")
    ));
}

#[test]
fn post_process_strips_before_lexicon_and_keeps_inserted_punctuation() {
    let mut seen = String::new();
    let (text, segments) = post_process_text(
        "你好标点句号。",
        "。",
        NumberConversion::Off,
        |stripped| {
            seen = stripped.to_owned();
            ("你好。".to_owned(), Vec::new())
        },
    );
    assert_eq!(seen, "你好标点句号");
    assert_eq!(text, "你好。");
    assert_eq!(segments, Vec::new());
}

#[test]
fn post_process_runs_number_conversion_after_lexicon() {
    let (text, segments) =
        post_process_text("共一百", "", NumberConversion::Digits, |stripped| {
            (stripped.to_owned(), Vec::new())
        });
    assert_eq!(text, "共100");
    assert_ne!(segments, Vec::new());
}

#[test]
fn post_process_handles_empty_text_after_strip() {
    let (text, segments) = post_process_text("。", "。", NumberConversion::Digits, |stripped| {
        assert_eq!(stripped, "");
        (stripped.to_owned(), Vec::new())
    });
    assert_eq!(text, "");
    assert_eq!(segments, Vec::new());
}

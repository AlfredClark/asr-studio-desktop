use std::collections::HashMap;

use super::archive::*;
use super::download::*;
use super::fs::*;
use super::registry::*;
use super::verify::*;

#[test]
fn retry_skips_fatal_failures() {
    // 空间不足 / 校验失败 / 包大小不符：重试无意义，直接失败
    for message in [
        "not enough disk space: need 1 bytes, only 0 available",
        "extracted model failed verification: [\"a.onnx\"]",
        "downloaded package size mismatch: 10 != 20",
    ] {
        assert!(
            !is_retryable_error(&anyhow::anyhow!("{message}")),
            "fatal failure should not retry: {message}"
        );
    }
    // 断网 / 停滞 / 服务端错误：退避重试
    for message in [
        "failed to start model download: timeout",
        "model download stalled: no data for 60s",
        "model download request failed: 503",
    ] {
        assert!(
            is_retryable_error(&anyhow::anyhow!("{message}")),
            "transient failure should retry: {message}"
        );
    }
}

#[test]
fn staging_dir_uses_dot_prefixed_name() {
    let root = std::path::Path::new("/data/models");
    assert_eq!(staging_dir(root, "demo"), root.join(".demo.extracting"));
}

#[test]
fn content_range_total_parses_last_segment() {
    assert_eq!(parse_content_range_total("bytes 100-200/1234"), Some(1234));
    assert_eq!(parse_content_range_total("bytes */5678"), Some(5678));
    assert_eq!(parse_content_range_total("garbage"), None);
    assert_eq!(parse_content_range_total("bytes 0-10/"), None);
}

#[test]
fn progress_event_name_is_stable() {
    assert_eq!(MODEL_DOWNLOAD_PROGRESS_EVENT, "model-download-progress");
}

#[test]
fn registry_ids_are_unique() {
    let mut ids: Vec<&str> = MODELS.iter().map(|spec| spec.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), MODELS.len());
}

#[test]
fn registry_entries_are_complete() {
    assert_ne!(MODELS.len(), 0);
    for spec in MODELS {
        assert_ne!(spec.files.len(), 0);
        if spec.manual {
            // 手工模型无发布包：目录名自洽、文件清单非空即合格
            assert_ne!(spec.dir_name, "");
            assert_eq!(spec.tarball, "");
            continue;
        }
        assert!(spec.tarball.ends_with(".tar.bz2"));
        assert_eq!(
            spec.dir_name,
            spec.tarball.strip_suffix(".tar.bz2").unwrap_or("")
        );
        assert!(spec.download_url().ends_with(spec.tarball));
        assert!(spec.files.iter().map(|file| file.size).sum::<u64>() > 0);
    }
}

#[test]
fn manual_models_use_presence_only_verification() {
    let manual: Vec<&ModelSpec> = MODELS.iter().filter(|spec| spec.manual).collect();
    assert_ne!(manual.len(), 0);
    for spec in manual {
        assert_eq!(spec.verify, VerifyMode::PresenceOnly);
    }
    // 精确口径仍是默认：历史条目不受新口径影响
    let int8 = find_spec("sense-voice-int8").expect("base sense voice exists");
    assert_eq!(int8.verify, VerifyMode::ExactSize);
    assert!(!int8.manual);
}

#[test]
fn category_dir_names_are_stable() {
    assert_eq!(ModelCategory::FunasrNano.dir_name(), "funasr-nano");
    assert_eq!(ModelCategory::Qwen3Asr.dir_name(), "qwen3-asr");
    assert_eq!(ModelCategory::SenseVoice.dir_name(), "sense-voice");
}

/// 在临时目录搭三档快照：全对 / 全缺 / 半缺，覆盖状态折叠分支
fn snapshot(dir: &std::path::Path, present: &[(&str, u64)]) {
    for (rel, size) in present {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, vec![0_u8; usize::try_from(*size).unwrap()]).unwrap();
    }
}

fn spec_files() -> Vec<RequiredFile> {
    vec![
        RequiredFile {
            path: "a.onnx",
            size: 4,
        },
        RequiredFile {
            path: "sub/b.txt",
            size: 2,
        },
    ]
}

#[test]
fn fold_status_covers_all_cases() {
    assert_eq!(fold_status(2, 2, 0), ModelStatus::Missing);
    assert_eq!(fold_status(2, 0, 0), ModelStatus::Ready);
    assert_eq!(fold_status(2, 1, 0), ModelStatus::Partial);
    assert_eq!(fold_status(2, 0, 1), ModelStatus::Partial);
}

#[test]
fn check_files_detects_missing_and_mismatch() {
    let dir = std::env::temp_dir().join("asr-studio-models-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    snapshot(&dir, &[("a.onnx", 4), ("sub/b.txt", 9)]);
    let (missing, mismatched) = check_files(&dir, &spec_files(), VerifyMode::ExactSize);
    assert_eq!(missing, Vec::<String>::new());
    assert_eq!(mismatched, vec!["sub/b.txt".to_owned()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn effective_custom_dir_trims_and_drops_empties() {
    assert_eq!(
        effective_custom_dir(Some(" /models/a ")),
        Some(String::from("/models/a"))
    );
    assert_eq!(effective_custom_dir(None), None);
    assert_eq!(effective_custom_dir(Some("")), None);
    assert_eq!(effective_custom_dir(Some("   ")), None);
}

#[test]
fn presence_only_ignores_size_mismatch() {
    let dir = std::env::temp_dir().join("asr-studio-models-presence-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 体积与清单不符但文件存在：精确口径判不完整，存在口径判通过
    snapshot(&dir, &[("a.onnx", 4), ("sub/b.txt", 9)]);
    let (missing, mismatched) = check_files(&dir, &spec_files(), VerifyMode::PresenceOnly);
    assert_eq!(missing, Vec::<String>::new());
    assert_eq!(mismatched, Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn registry_sizes_fit_js_number() {
    // 前端 `number` 在 2^53 内精确：体积字段按 `u64` 全量透出，不再压到 `u32`
    const MAX_SAFE: u64 = 9_007_199_254_740_991;
    for spec in MODELS {
        assert!(spec.tarball_bytes <= MAX_SAFE);
        assert!(spec.files.iter().map(|file| file.size).sum::<u64>() <= MAX_SAFE);
    }
}

#[test]
fn throttle_allows_first_emit() {
    let mut throttle = ProgressThrottle::new();
    assert!(throttle.allow(0, Some(100)));
}

/// 就地打小包：`entries` 为包内路径与内容，返回 tar.bz2 路径
fn make_package(name: &str, entries: &[(&str, &[u8])]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("asr-studio-models-extract-test");
    std::fs::create_dir_all(&dir).unwrap();
    let out: std::path::PathBuf = dir.join(format!("{name}.tar.bz2"));
    let _ = std::fs::remove_file(&out);
    let file = std::fs::File::create(&out).unwrap();
    let encoder = bzip2::write::BzEncoder::new(file, bzip2::Compression::fast());
    let mut archive = tar::Builder::new(encoder);
    for (path, content) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_cksum();
        archive.append_data(&mut header, path, *content).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap();
    out
}

#[test]
fn extract_keeps_single_top_dir_name() {
    let root = std::env::temp_dir().join("asr-studio-models-extract-target");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let part = make_package(
        "single",
        &[("top/a.onnx", b"1234"), ("top/sub/b.txt", b"56")],
    );
    let mut seen = Vec::new();
    extract_inner(
        &mut |payload: DownloadProgress| seen.push(payload),
        "demo",
        &root,
        "cat",
        "top",
        &part,
    )
    .unwrap();
    assert!(root.join("cat/top/a.onnx").is_file());
    assert!(root.join("cat/top/sub/b.txt").is_file());
    assert_eq!(seen.len(), 2);
    assert!(
        seen.iter()
            .all(|payload| payload.phase == DownloadPhase::Extract)
    );
    assert_eq!(seen.last().unwrap().current.as_deref(), Some("b.txt"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn extract_wraps_flat_files_with_package_name() {
    let root = std::env::temp_dir().join("asr-studio-models-extract-flat");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let part = make_package("flat", &[("a.onnx", b"1234"), ("b.txt", b"56")]);
    let mut seen = 0_usize;
    extract_inner(
        &mut |_: DownloadProgress| seen += 1,
        "demo",
        &root,
        "cat",
        "wrapped",
        &part,
    )
    .unwrap();
    assert!(root.join("cat/wrapped/a.onnx").is_file());
    assert_eq!(seen, 2);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn file_states_marks_ready_missing_and_mismatch() {
    let files = spec_files();
    let states = file_states(&files, &[], &[], &HashMap::new());
    assert!(
        states
            .iter()
            .all(|entry| entry.status == ModelStatus::Ready)
    );

    let states = file_states(
        &files,
        &["a.onnx".to_owned()],
        &["sub/b.txt".to_owned()],
        &HashMap::new(),
    );
    let by_path: std::collections::HashMap<&str, &ModelFileEntry> = states
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect();
    assert_eq!(by_path["a.onnx"].status, ModelStatus::Missing);
    assert_eq!(by_path["sub/b.txt"].status, ModelStatus::Partial);
    // 父目录部分缺失即不完整
    assert_eq!(by_path["sub"].status, ModelStatus::Partial);
    assert!(by_path["sub"].is_dir);
}

#[test]
fn file_states_folds_fully_missing_dir() {
    let files = spec_files();
    let states = file_states(
        &files,
        &["a.onnx".to_owned(), "sub/b.txt".to_owned()],
        &[],
        &HashMap::new(),
    );
    let sub = states.iter().find(|entry| entry.path == "sub").unwrap();
    assert_eq!(sub.status, ModelStatus::Missing);
    // 目录大小为所含期望之和，结果按路径排序
    let paths: Vec<&str> = states.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, vec!["a.onnx", "sub", "sub/b.txt"]);
    assert_eq!(sub.size, 2);
}

#[test]
fn file_states_prefers_actual_sizes() {
    let files = spec_files();
    let actual: HashMap<String, u64> = std::iter::once(("a.onnx".to_owned(), 10_u64)).collect();
    let states = file_states(&files, &[], &[], &actual);
    let by_path: std::collections::HashMap<&str, &ModelFileEntry> = states
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect();
    // 实测优先：a.onnx 展示 10；无实测的回落清单值
    assert_eq!(by_path["a.onnx"].size, 10);
    assert_eq!(by_path["sub/b.txt"].size, 2);
}

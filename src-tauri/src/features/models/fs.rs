//! 模型目录解析、校验文件与磁盘空间工具。

use anyhow::Context;
use std::collections::HashMap;
use tauri::Manager;

use super::registry::{MODELS_DIR_NAME, ModelSpec, ModelStatus, RequiredFile, VerifyMode};

/// 模型根目录：`<app_data>/models/`，不存在即建
pub(super) fn models_root(app: &tauri::AppHandle) -> anyhow::Result<std::path::PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .context("failed to resolve app data dir")?
        .join(MODELS_DIR_NAME);
    std::fs::create_dir_all(&dir).context("failed to create models dir")?;
    Ok(dir)
}

/// 模型目录：`<app_data>/models/<分类>/<包目录>/`，不存在不建（`Missing` 态无路径副作用）
pub fn model_dir(app: &tauri::AppHandle, spec: &ModelSpec) -> anyhow::Result<std::path::PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .context("failed to resolve app data dir")?
        .join(MODELS_DIR_NAME)
        .join(spec.category.dir_name())
        .join(spec.dir_name);
    Ok(dir)
}

/// 用户指定目录的有效值：trim 后非空即用，否则回落应用管理目录（纯函数，可单测）
pub(super) fn effective_custom_dir(custom: Option<&str>) -> Option<String> {
    custom
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(str::to_owned)
}

/// 解析模型实际目录：命中用户指定目录即用，否则回落应用管理目录；
/// 用户目录不强制匹配包目录名，存在性不校验（缺失按 `Missing` 处理）
pub fn resolve_model_dir(
    app: &tauri::AppHandle,
    spec: &ModelSpec,
) -> anyhow::Result<std::path::PathBuf> {
    let custom = effective_custom_dir(
        crate::cores::config::load_custom_model_dirs(app)
            .get(spec.id)
            .map(String::as_str),
    );
    custom.map_or_else(
        || model_dir(app, spec),
        |dir| Ok(std::path::PathBuf::from(dir)),
    )
}

/// 是否命中用户指定目录；下载与删除据此拒绝（仅校验与使用）
pub fn is_custom_dir(app: &tauri::AppHandle, spec: &ModelSpec) -> bool {
    effective_custom_dir(
        crate::cores::config::load_custom_model_dirs(app)
            .get(spec.id)
            .map(String::as_str),
    )
    .is_some()
}

/// 逐项核对必需文件：返回（缺失，大小不符）；`PresenceOnly` 口径下只验存在，不比对字节数
pub(super) fn check_files(
    dir: &std::path::Path,
    files: &[RequiredFile],
    verify: VerifyMode,
) -> (Vec<String>, Vec<String>) {
    let mut missing = Vec::new();
    let mut mismatched = Vec::new();
    for file in files {
        let path = dir.join(file.path);
        match std::fs::metadata(&path) {
            Ok(meta)
                if meta.is_file()
                    && (verify == VerifyMode::PresenceOnly || meta.len() == file.size) => {}
            Ok(meta) if meta.is_file() => mismatched.push(file.path.to_owned()),
            _ => missing.push(file.path.to_owned()),
        }
    }
    (missing, mismatched)
}

/// 实测各清单文件的磁盘体积：存在即实测，不存在记 0；`PresenceOnly` 口径的展示用
pub(super) fn stat_sizes(dir: &std::path::Path, files: &[RequiredFile]) -> HashMap<String, u64> {
    files
        .iter()
        .map(|file| {
            let size = std::fs::metadata(dir.join(file.path))
                .ok()
                .filter(std::fs::Metadata::is_file)
                .map_or_default(|meta| meta.len());
            (file.path.to_owned(), size)
        })
        .collect()
}

/// 核对结果折叠成状态：全对就绪，全缺失为缺失，其余为部分
pub(super) const fn fold_status(
    file_count: usize,
    missing: usize,
    mismatched: usize,
) -> ModelStatus {
    if missing == file_count {
        ModelStatus::Missing
    } else if missing == 0 && mismatched == 0 {
        ModelStatus::Ready
    } else {
        ModelStatus::Partial
    }
}

/// 所在卷剩余字节数；取不到返回 `None`（调用方放行，靠写入失败兜底）
pub(super) fn free_bytes(dir: &std::path::Path) -> Option<u64> {
    #[cfg(unix)]
    {
        free_bytes_unix(dir)
    }
    #[cfg(windows)]
    {
        free_bytes_windows(dir)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        None
    }
}

/// Unix 剩余空间：`statvfs` 的非特权可用块数；失败返回 `None`
#[cfg(unix)]
pub(super) fn free_bytes_unix(dir: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt as _;

    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY：`statvfs` 只读 path 指向的 NUL 结尾串并写入 `stat`，两者生命周期覆盖调用
    if unsafe { libc::statvfs(path.as_ptr(), &raw mut stat) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    {
        // `statvfs` 块计数字段位宽随平台而异（Linux u64 / macOS u32），`as` 在两边都成立
        (stat.f_bsize as u64).checked_mul(stat.f_bavail as u64)
    }
}

/// Windows 剩余空间：`GetDiskFreeSpaceExW` 的调用方可用字节数；失败返回 `None`
#[cfg(windows)]
pub(super) fn free_bytes_windows(dir: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt as _;

    // 与 `features::focus` 同口径：仅声明用到的单个 Win32 函数，不引入 `windows` 重依赖
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            free_total: *mut u64,
        ) -> i32;
    }

    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free_to_caller: u64 = 0;
    // SAFETY：宽串 NUL 结尾且调用期间存活；后两个出参传空指针表示不关心
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_to_caller,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    Some(free_to_caller)
}

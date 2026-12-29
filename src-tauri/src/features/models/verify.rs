//! 模型本机状态校验、目录树、打开与删除操作。

use anyhow::Context;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;

use super::download::lock_downloads;
use super::fs::{
    check_files, effective_custom_dir, fold_status, is_custom_dir, model_dir, models_root,
    resolve_model_dir, stat_sizes,
};
use super::registry::{
    MODELS, ModelCategory, ModelStatus, RELEASE_PAGE_URL, RequiredFile, find_spec,
};

/// 前端展示的模型条目：状态由后端实时判定，前端不做本地推断
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ModelEntry {
    /// 模型 id（与 `ModelSpec::id` 一一对应）
    pub id: String,
    /// 所属分类
    pub category: ModelCategory,
    /// 展示名
    pub display_name: String,
    /// 压缩包字节数（展示用；`u64` 全量，JS 侧 `number` 在 2^53 内精确，见 `registry_sizes_fit_js_number`）
    /// `specta` 禁止直接导出 `u64`（防精度丢失），此处声明为 `u32` 即 TS `number`（仅 TS 侧类型，
    /// 运行时 serde 仍按 `u64` 精确序列化，2^53 内与前端无损会合）
    #[specta(type = u32)]
    pub tarball_bytes: u64,
    /// 必需文件字节数之和（展示用；手工模型为清单参考值），精度口径同上
    #[specta(type = u32)]
    pub required_bytes: u64,
    /// 本地实占字节数（磁盘实测之和；目录缺失记 0），精度口径同上
    #[specta(type = u32)]
    pub local_bytes: u64,
    /// 本机状态
    pub status: ModelStatus,
    /// 模型目录绝对路径（`Missing` 时为 `None`，用户指定目录缺失同样为 `None`）
    pub local_path: Option<String>,
    /// 用户指定的模型目录（`None` 表示走应用管理目录）
    pub custom_dir: Option<String>,
    /// 是否手工放置：无下载直链，详情页隐藏下载入口
    pub manual: bool,
    /// 发布页地址（“前往下载页”按钮用）
    pub page_url: String,
}

/// 模型文件条目：清单内必需文件及其父目录，供详情页渲染目录树核对缺失
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ModelFileEntry {
    /// 相对包顶层目录的路径，分隔符统一 `/`，目录不带尾部分隔符
    pub path: String,
    /// 展示字节数（磁盘实测优先，缺失回落清单值；目录为所含展示之和），精度口径同 `ModelEntry`
    #[specta(type = u32)]
    pub size: u64,
    /// 是否为目录
    pub is_dir: bool,
    /// 本文件/目录的核对结论：就绪 / 不完整（缺失或大小不符）/ 未下载（整目录缺失）
    pub status: ModelStatus,
}

/// 列出模型目录树：仅含清单必需文件及其父目录，按相对路径排序；
/// 包外多放的文件不展示（核对以清单为准，与 `verify_model` 同口径）
pub fn list_model_files(app: &tauri::AppHandle, id: &str) -> anyhow::Result<Vec<ModelFileEntry>> {
    let spec = find_spec(id).context("unknown model id")?;
    let dir = resolve_model_dir(app, spec)?;
    let (missing, mismatched) = if dir.is_dir() {
        check_files(&dir, spec.files, spec.verify)
    } else {
        (
            spec.files.iter().map(|file| file.path.to_owned()).collect(),
            Vec::new(),
        )
    };
    let actual = stat_sizes(&dir, spec.files);
    Ok(file_states(spec.files, &missing, &mismatched, &actual))
}

/// 单个清单文件的核对结论，供目录聚合复用
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FileVerdict {
    Ready,
    Missing,
    Mismatched,
}

/// 目录聚合累加器：大小取所含期望之和
#[derive(Default)]
pub(super) struct FolderFold {
    size: u64,
    total: usize,
    missing: usize,
    bad: usize,
}

/// 组装目录树：纯函数，可单测；`missing`/`mismatched` 来自 `check_files`；
/// `actual` 为磁盘实测体积（缺失记 0），展示优先用实测、缺失回落清单值
pub(super) fn file_states(
    files: &[RequiredFile],
    missing: &[String],
    mismatched: &[String],
    actual: &HashMap<String, u64>,
) -> Vec<ModelFileEntry> {
    let verdict = |path: &str| {
        if missing.iter().any(|name| name == path) {
            FileVerdict::Missing
        } else if mismatched.iter().any(|name| name == path) {
            FileVerdict::Mismatched
        } else {
            FileVerdict::Ready
        }
    };
    let shown_size = |path: &str, expected: u64| actual.get(path).copied().unwrap_or(expected);
    let mut out: Vec<ModelFileEntry> = files
        .iter()
        .map(|file| {
            let status = match verdict(file.path) {
                FileVerdict::Ready => ModelStatus::Ready,
                FileVerdict::Missing => ModelStatus::Missing,
                FileVerdict::Mismatched => ModelStatus::Partial,
            };
            ModelFileEntry {
                path: file.path.to_owned(),
                size: shown_size(file.path, file.size),
                is_dir: false,
                status,
            }
        })
        .collect();
    // 父目录聚合：大小取所含展示之和；全缺失即未下载，部分即不完整
    let mut folders: std::collections::BTreeMap<&str, FolderFold> =
        std::collections::BTreeMap::new();
    for file in files {
        let file_verdict = verdict(file.path);
        let mut start = 0;
        while let Some(end) = file.path[start..].find('/').map(|pos| start + pos) {
            let fold = folders.entry(&file.path[..end]).or_default();
            fold.size = fold.size.saturating_add(shown_size(file.path, file.size));
            fold.total += 1;
            match file_verdict {
                FileVerdict::Missing => {
                    fold.missing += 1;
                    fold.bad += 1;
                }
                FileVerdict::Mismatched => fold.bad += 1,
                FileVerdict::Ready => {}
            }
            start = end + 1;
        }
    }
    for (dir, fold) in folders {
        let status = if fold.bad == 0 {
            ModelStatus::Ready
        } else if fold.missing == fold.total {
            ModelStatus::Missing
        } else {
            ModelStatus::Partial
        };
        out.push(ModelFileEntry {
            path: dir.to_owned(),
            size: fold.size,
            is_dir: true,
            status,
        });
    }
    out.sort_by(|left, right| left.path.cmp(&right.path));
    out
}

/// 校验报告：`missing` 与 `mismatched` 均为空即就绪
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct VerifyReport {
    /// 模型 id
    pub id: String,
    /// 校验结论
    pub status: ModelStatus,
    /// 缺失的必需文件（相对包顶层目录）
    pub missing: Vec<String>,
    /// 大小不符的必需文件（相对包顶层目录）
    pub mismatched: Vec<String>,
}

/// 列出全部模型及其本机状态；下载中的模型强制标 `Downloading`
pub fn list_models(app: &tauri::AppHandle) -> Vec<ModelEntry> {
    let running: std::collections::HashSet<&str> = lock_downloads().keys().copied().collect();
    // 用户目录映射一次读出：逐模型 `load_config` 是 13 键全量，清单页 9 模型即百余次读盘
    let custom_dirs = crate::cores::config::load_custom_model_dirs(app);
    MODELS
        .iter()
        .map(|spec| {
            let custom = effective_custom_dir(custom_dirs.get(spec.id).map(String::as_str));
            let (status, local_path, local_bytes) = match resolve_model_dir(app, spec) {
                Ok(dir) if dir.is_dir() => {
                    let (missing, mismatched) = check_files(&dir, spec.files, spec.verify);
                    // 实占体积一次读出：与 `list_model_files` 同口径（磁盘实测，缺失记 0）
                    let local_bytes = stat_sizes(&dir, spec.files).values().sum();
                    let status = fold_status(spec.files.len(), missing.len(), mismatched.len());
                    let status = if running.contains(spec.id) && status != ModelStatus::Ready {
                        ModelStatus::Downloading
                    } else {
                        status
                    };
                    (
                        status,
                        Some(dir.to_string_lossy().into_owned()),
                        local_bytes,
                    )
                }
                _ => {
                    let status = if running.contains(spec.id) {
                        ModelStatus::Downloading
                    } else {
                        ModelStatus::Missing
                    };
                    (status, None, 0)
                }
            };
            ModelEntry {
                id: spec.id.to_owned(),
                category: spec.category,
                display_name: spec.display_name.to_owned(),
                tarball_bytes: spec.tarball_bytes,
                required_bytes: spec.files.iter().map(|file| file.size).sum(),
                local_bytes,
                status,
                local_path,
                manual: spec.manual,
                custom_dir: custom,
                page_url: RELEASE_PAGE_URL.to_owned(),
            }
        })
        .collect()
}

/// 重新扫描校验：手动放置文件后点此确认；目录不存在即为缺失
pub fn verify_model(app: &tauri::AppHandle, id: &str) -> anyhow::Result<VerifyReport> {
    let spec = find_spec(id).context("unknown model id")?;
    let dir = resolve_model_dir(app, spec)?;
    let (missing, mismatched) = if dir.is_dir() {
        check_files(&dir, spec.files, spec.verify)
    } else {
        (
            spec.files.iter().map(|file| file.path.to_owned()).collect(),
            Vec::new(),
        )
    };
    Ok(VerifyReport {
        id: id.to_owned(),
        status: fold_status(spec.files.len(), missing.len(), mismatched.len()),
        missing,
        mismatched,
    })
}

/// 在系统文件管理器中打开模型根目录（不存在即建，保证可点）
pub fn open_models_root(app: &tauri::AppHandle) -> anyhow::Result<()> {
    use anyhow::Context;
    use tauri_plugin_opener::OpenerExt;

    let dir = models_root(app)?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
        .context("failed to open models dir")?;
    Ok(())
}

/// 在系统文件管理器中打开单个模型目录（不存在即建，保证可点）
pub fn open_model_dir(app: &tauri::AppHandle, id: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    use tauri_plugin_opener::OpenerExt;

    let spec = find_spec(id).context("unknown model id")?;
    let dir = resolve_model_dir(app, spec)?;
    std::fs::create_dir_all(&dir).context("failed to create model dir")?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
        .context("failed to open model dir")?;
    Ok(())
}

/// 删除模型目录；下载中拒绝，避免与写任务交错；
/// 用户指定目录的模型拒绝删除（仅校验与使用），先取消指定再删应用目录
pub fn delete_model(app: &tauri::AppHandle, id: &str) -> anyhow::Result<()> {
    let spec = find_spec(id).context("unknown model id")?;
    if is_custom_dir(app, spec) {
        anyhow::bail!("custom model dir cannot be deleted, clear the custom dir first");
    }
    if lock_downloads().contains_key(spec.id) {
        anyhow::bail!("model is downloading");
    }
    let dir = model_dir(app, spec)?;
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir).context("failed to remove model dir")?;
    }
    crate::features::tray::invalidate_models();
    crate::cores::tray::refresh_menu(app);
    Ok(())
}

/// 指定 / 取消指定某模型的用户目录：`path` 为 `None` 时清除映射、回归应用管理；
/// 仅解绑不碰用户文件，返回写后的最新配置
pub fn set_custom_model_dir(
    app: &tauri::AppHandle,
    id: &str,
    path: Option<&str>,
) -> anyhow::Result<crate::cores::config::Config> {
    find_spec(id).context("unknown model id")?;
    crate::features::tray::invalidate_models();
    crate::cores::config::set_custom_model_dir(app, id, path)
}

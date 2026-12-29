//! 模型发布包解压：bzip2 tar 流式解包到暂存目录并归位。

use anyhow::Context;

use super::download::{DownloadProgress, emit_progress, staging_dir};
use super::fs::models_root;
use super::registry::{DownloadPhase, ModelSpec};

/// 解压发布包：阻塞 IO 走 `spawn_blocking`，不占异步运行时；进度按条目推送
pub(super) async fn extract_package(
    app: &tauri::AppHandle,
    spec: &ModelSpec,
    part: &std::path::Path,
) -> anyhow::Result<()> {
    let app = app.clone();
    let id = spec.id.to_owned();
    let dir_name = spec.dir_name.to_owned();
    let category = spec.category.dir_name().to_owned();
    let part = part.to_owned();
    let models_root = models_root(&app)?;
    tokio::task::spawn_blocking(move || {
        let mut emit = |payload: DownloadProgress| emit_progress(&app, payload);
        extract_inner(&mut emit, &id, &models_root, &category, &dir_name, &part)
    })
    .await
    .context("extract task failed")??;
    Ok(())
}

/// 解压实现（阻塞）：读包 → 落临时目录 → 顶层目录原名移到分类下；
///
/// 进度经调用方传入的 `emit` 回调推送，与 Tauri 运行时解耦，可单测。
pub(super) fn extract_inner(
    emit: &mut dyn FnMut(DownloadProgress),
    id: &str,
    models_root: &std::path::Path,
    category: &str,
    dir_name: &str,
    part: &std::path::Path,
) -> anyhow::Result<()> {
    let staging = staging_dir(models_root, id);
    if staging.is_dir() {
        std::fs::remove_dir_all(&staging).context("failed to clear staging dir")?;
    }
    std::fs::create_dir_all(&staging).context("failed to create staging dir")?;

    let file = std::fs::File::open(part).context("failed to open package")?;
    let decoder = bzip2::read::BzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    for (index, entry) in archive
        .entries()
        .context("failed to list package")?
        .enumerate()
    {
        let mut entry = entry.context("failed to read package entry")?;
        let name = entry
            .path()
            .context("failed to read entry path")?
            .to_string_lossy()
            .into_owned();
        entry
            .unpack_in(&staging)
            .context("failed to unpack package entry")?;
        emit(DownloadProgress {
            id: id.to_owned(),
            phase: DownloadPhase::Extract,
            downloaded: u64::try_from(index + 1).unwrap_or(u64::MAX),
            total: None,
            current: Some(file_name_of(&name)),
        });
    }

    // 顶层目录原名保留：单顶层目录直接改名归位（与手动放置零差异）；
    // 包内散文件则按包名建目录裹一层，保证布局统一
    let mut tops: Vec<std::path::PathBuf> = std::fs::read_dir(&staging)
        .context("failed to list staging dir")?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    tops.sort();
    let target_parent = models_root.join(category);
    std::fs::create_dir_all(&target_parent).context("failed to create category dir")?;
    let target = target_parent.join(dir_name);
    if target.is_dir() {
        std::fs::remove_dir_all(&target).context("failed to clear existing model dir")?;
    }
    if tops.len() == 1 && tops[0].is_dir() {
        std::fs::rename(&tops[0], &target).context("failed to move model dir")?;
    } else {
        std::fs::create_dir_all(&target).context("failed to create model dir")?;
        for top in &tops {
            let name = top
                .file_name()
                .context("failed to read staged name")
                .map(ToOwned::to_owned)?;
            std::fs::rename(top, target.join(name)).context("failed to move staged entry")?;
        }
    }
    std::fs::remove_dir_all(&staging).ok();
    Ok(())
}

/// 取路径末段展示名：解压事件里只给文件名，不暴露完整包内路径
pub(super) fn file_name_of(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

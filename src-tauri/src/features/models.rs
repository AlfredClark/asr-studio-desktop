//! 模型管理门面：注册表、校验、下载与解压拆为子模块。
#![allow(unused_imports)]

mod archive;
mod download;
mod fs;
mod registry;
mod verify;

#[cfg(test)]
mod tests;

pub use download::{DownloadProgress, cancel_download, download_model};
pub use fs::{is_custom_dir, model_dir, resolve_model_dir};
pub use registry::{
    DownloadPhase, MODEL_DOWNLOAD_PROGRESS_EVENT, MODELS, MODELS_DIR_NAME, ModelCategory,
    ModelSpec, ModelStatus, RELEASE_DOWNLOAD_BASE_URL, RELEASE_PAGE_URL, RequiredFile, VerifyMode,
    find_spec,
};
pub use verify::{
    ModelEntry, ModelFileEntry, VerifyReport, delete_model, list_model_files, list_models,
    open_model_dir, open_models_root, set_custom_model_dir, verify_model,
};

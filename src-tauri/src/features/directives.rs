//! 指令业务门面：输入类型、校验、CRUD、键位映射、回放与导入导出拆为子模块。
#![allow(unused_imports)]

mod crud;
mod io;
mod keymap;
mod replay;
mod types;
mod validation;

#[cfg(test)]
mod tests;

pub use crud::{
    create_directive, delete_directive, list_directives, move_directive, move_directive_to,
    relocate, update_directive,
};
pub use io::{
    DIRECTIVES_EXPORT_FORMAT, DIRECTIVES_EXPORT_VERSION, DirectiveExportEntry, DirectivesExport,
    DirectivesImportSummary, MAX_IMPORT_BYTES, MAX_IMPORT_DIRECTIVES, build_directives_export,
    build_imported_directive, check_import_limits, export_directives_to_file,
    import_directives_from_file, parse_directives_export,
};
pub use keymap::{enigo_key, enigo_key_common, enigo_key_platform};
pub use replay::{ReplayReport, replay_directive, replay_text_directive};
pub use types::{DirectivePatch, NewDirective};
pub use validation::{
    check_actions_balanced, check_operation, check_trigger_pinyin_unique, check_trigger_unique,
    clamp_interval_ms, clamp_tolerance, normalize_insert_text, normalize_trigger_text,
    resolve_trigger_pinyin,
};

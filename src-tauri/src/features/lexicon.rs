//! 词库后处理门面：匹配、CRUD、批量操作、快捷收录与导入导出拆为子模块。
#![allow(unused_imports)]

mod batch;
mod crud;
mod io;
mod matching;
mod quick_add;
mod types;

#[cfg(test)]
mod tests;

pub use crate::cores::pinyin_text::suggest_pinyin;

pub use batch::{copy_entries, move_entries};
pub use crud::{
    clamp_weight, create_entry, create_group, delete_entries, delete_entry, delete_group,
    list_snapshot, move_group, rename_group, set_active_groups, set_entries_enabled, update_entry,
};
pub use io::{
    LEXICON_EXPORT_FORMAT, LEXICON_EXPORT_VERSION, LexiconExportEntry, LexiconGroupExport,
    LexiconImportSummary, build_group_export, export_group_to_file, import_group_from_file,
};
pub use matching::{
    apply_detailed, apply_lexicon_detailed, build_segments, parse_pinyin, resolve_entries,
};
pub use quick_add::{quick_add_entries, quick_add_selection};
pub use types::{
    AppliedSpan, LexiconBatchCopySummary, LexiconSnapshot, MoveDirection, QuickLexiconSummary,
    ResolvedEntry, TextSegment, TextSegmentKind, WEIGHT_MAX, WEIGHT_MIN,
};

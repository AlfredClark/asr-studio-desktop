//! 词库分组导入导出：JSON 格式、限额校验与归一化。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::cores::lexicon::{LexiconEntry, LexiconGroup};
use crate::cores::pinyin_text::suggest_pinyin;

use super::crud::clamp_weight;
use super::matching::parse_pinyin;

/// 分组导出文件标识：导入时校验，不符直接拒绝
pub const LEXICON_EXPORT_FORMAT: &str = "asr-studio-lexicon-group";
/// 分组导出文件版本：仅当前版本可读
pub const LEXICON_EXPORT_VERSION: u32 = 1;
/// 导入文件上限：正常导出仅几十 KB，超限视为误选或恶意文件，直接拒绝不读全量
pub(super) const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;
/// 导入词条上限：超限直接拒绝，避免单次 `modify` 持锁过久
pub(super) const MAX_IMPORT_ENTRIES: usize = 5000;

const _: () = {
    assert!(MAX_IMPORT_BYTES > 0);
    assert!(MAX_IMPORT_ENTRIES > 0);
};

/// 导入输入校验：文件体积与条目数双封顶；纯函数，可单测
pub(super) fn check_import_limits(size: u64, entries: usize) -> anyhow::Result<()> {
    if size > MAX_IMPORT_BYTES {
        anyhow::bail!("lexicon file too large: {size} bytes exceeds {MAX_IMPORT_BYTES} limit");
    }
    if entries > MAX_IMPORT_ENTRIES {
        anyhow::bail!(
            "lexicon file has too many entries: {entries} exceeds {MAX_IMPORT_ENTRIES} limit"
        );
    }
    Ok(())
}

/// 分组导出文件体：无 id（导入时重生成），无全局标记（导入恒建普通分组）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexiconGroupExport {
    /// 文件标识
    pub format: String,
    /// 文件版本
    pub version: u32,
    /// 分组名
    pub name: String,
    /// 词条（拼音为落盘形态：单空格连接）
    pub entries: Vec<LexiconExportEntry>,
}

/// 导出文件中的词条：权重与启用态原样保留
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexiconExportEntry {
    /// 词面
    pub text: String,
    /// 拼音（空格分隔）
    pub pinyin: String,
    /// 权重，缺省 0
    #[serde(default)]
    pub weight: i32,
    /// 是否启用，缺省开
    #[serde(default = "default_export_enabled")]
    pub enabled: bool,
}

/// 导出词条启用缺省：与新建词条缺省一致
pub(super) const fn default_export_enabled() -> bool {
    true
}

/// 导入分组摘要：新建分组信息 + 落盘统计，前端据此提示并切组查看
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LexiconImportSummary {
    /// 新建分组 id
    pub id: String,
    /// 新建分组名（重名已加后缀）
    pub name: String,
    /// 成功创建词条数
    pub created: u32,
    /// 跳过数（空词面 / 空拼音 / 文件内重复）
    pub skipped: u32,
}

/// 归一化后的待落盘词条：纯数据，可单测
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NormalizedImportEntry {
    pub(super) text: String,
    pub(super) pinyin: String,
    pub(super) weight: i32,
    pub(super) enabled: bool,
}

/// 组装分组导出体：纯函数，可单测往返
pub fn build_group_export(name: String, entries: Vec<LexiconExportEntry>) -> LexiconGroupExport {
    LexiconGroupExport {
        format: LEXICON_EXPORT_FORMAT.to_owned(),
        version: LEXICON_EXPORT_VERSION,
        name,
        entries,
    }
}

/// 导出分组到 JSON 文件：未知分组拒绝；返回词条数供提示
pub fn export_group_to_file(app: &tauri::AppHandle, id: &str, path: &str) -> anyhow::Result<u32> {
    use anyhow::Context;

    let data = crate::cores::lexicon::load_data(app);
    let Some(group) = data.groups.iter().find(|group| group.id == id) else {
        anyhow::bail!("unknown lexicon group");
    };
    let group_entries: Vec<LexiconExportEntry> = data
        .entries
        .iter()
        .filter(|entry| entry.group_id == id)
        .map(|entry| LexiconExportEntry {
            text: entry.text.clone(),
            pinyin: entry.pinyin.clone(),
            weight: entry.weight,
            enabled: entry.enabled,
        })
        .collect();
    let count = group_entries.len();
    let payload = build_group_export(group.name.clone(), group_entries);
    std::fs::write(
        path,
        serde_json::to_string_pretty(&payload).context("failed to serialize lexicon export")?,
    )
    .with_context(|| format!("failed to write lexicon export to {path}"))?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

/// 解析导入文件体：标识 / 版本 / 组名校验
pub(super) fn parse_group_export(raw: &str) -> anyhow::Result<LexiconGroupExport> {
    use anyhow::Context;

    let parsed: LexiconGroupExport = serde_json::from_str(raw).context("invalid lexicon file")?;
    if parsed.format != LEXICON_EXPORT_FORMAT {
        anyhow::bail!("unsupported lexicon file");
    }
    if parsed.version != LEXICON_EXPORT_VERSION {
        anyhow::bail!("unsupported lexicon file version");
    }
    if parsed.name.trim().is_empty() {
        anyhow::bail!("lexicon group name must not be empty");
    }
    Ok(parsed)
}

/// 归一化导入条目：空词面 / 空拼音跳过，文件内（词面 + 归一拼音）配对去重；
/// 空拼音先自动建议，仍为空则跳过
pub(super) fn normalize_import_entries(
    items: &[LexiconExportEntry],
) -> (Vec<NormalizedImportEntry>, u32) {
    let mut seen = std::collections::HashSet::new();
    let mut valid = Vec::new();
    let mut skipped = 0u32;
    for item in items {
        let text = item.text.trim().to_owned();
        if text.is_empty() {
            skipped += 1;
            continue;
        }
        let mut syllables = parse_pinyin(&item.pinyin);
        if syllables.is_empty() {
            syllables = parse_pinyin(&suggest_pinyin(&text));
        }
        if syllables.is_empty() {
            skipped += 1;
            continue;
        }
        let pinyin = syllables.join(" ");
        if !seen.insert((text.clone(), pinyin.clone())) {
            skipped += 1;
            continue;
        }
        valid.push(NormalizedImportEntry {
            text,
            pinyin,
            weight: clamp_weight(item.weight),
            enabled: item.enabled,
        });
    }
    (valid, skipped)
}

/// 导入重名消解：已存在则追加 ` (2)`、` (3)`……直到唯一（仅比普通分组名）
pub(super) fn unique_group_name(existing: &[LexiconGroup], name: &str) -> String {
    if !existing
        .iter()
        .any(|group| !group.is_global && group.name == name)
    {
        return name.to_owned();
    }
    let mut index = 2u32;
    loop {
        let candidate = format!("{name} ({index})");
        if !existing
            .iter()
            .any(|group| !group.is_global && group.name == candidate)
        {
            return candidate;
        }
        index += 1;
    }
}

/// 从 JSON 文件导入分组：新建分组并落盘；返回摘要供前端提示与切组
pub fn import_group_from_file(
    app: &tauri::AppHandle,
    path: &str,
) -> anyhow::Result<LexiconImportSummary> {
    use anyhow::Context;

    // 先看体积再读全量：对话框 `filters` 只防君子，误选大文件直接拒绝不 OOM
    let size = std::fs::metadata(path).map_or(u64::MAX, |meta| meta.len());
    check_import_limits(size, 0)?;
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read lexicon file {path}"))?;
    let parsed = parse_group_export(&raw)?;
    check_import_limits(size, parsed.entries.len())?;
    let (valid, skipped) = normalize_import_entries(&parsed.entries);
    crate::cores::lexicon::modify(app, |data| {
        let name = unique_group_name(&data.groups, parsed.name.trim());
        let group = LexiconGroup {
            id: crate::cores::lexicon::new_group_id(&data.groups),
            name: name.clone(),
            is_global: false,
        };
        let summary = LexiconImportSummary {
            id: group.id.clone(),
            name,
            created: u32::try_from(valid.len()).unwrap_or(u32::MAX),
            skipped,
        };
        data.groups.push(group);
        for item in &valid {
            data.entries.push(LexiconEntry {
                id: crate::cores::lexicon::new_entry_id(&data.entries),
                group_id: summary.id.clone(),
                text: item.text.clone(),
                pinyin: item.pinyin.clone(),
                weight: item.weight,
                enabled: item.enabled,
            });
        }
        Ok(summary)
    })
}

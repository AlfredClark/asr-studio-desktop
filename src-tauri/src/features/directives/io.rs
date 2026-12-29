//! 指令导入导出：JSON 格式、限额校验与逐条导入。

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::cores::directives::{Directive, DirectiveAction};

use super::types::NewDirective;
use super::validation::{
    check_operation, check_trigger_pinyin_unique, check_trigger_unique, clamp_interval_ms,
    clamp_tolerance, normalize_insert_text, normalize_trigger_text, resolve_trigger_pinyin,
};

/// 指令导出文件标识：导入时校验，不符直接拒绝
pub const DIRECTIVES_EXPORT_FORMAT: &str = "asr-studio-directives";
/// 指令导出文件版本：仅当前版本可读
pub const DIRECTIVES_EXPORT_VERSION: u32 = 1;
/// 导入文件上限：正常导出仅几十 KB，超限视为误选或恶意文件，直接拒绝不读全量
pub const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;
/// 导入指令上限：超限直接拒绝，避免单次 `modify` 持锁过久
pub const MAX_IMPORT_DIRECTIVES: usize = 1000;

/// 指令导出文件体：无 id（导入时重生成）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectivesExport {
    /// 文件标识
    pub format: String,
    /// 文件版本
    pub version: u32,
    /// 指令（全量字段原样保留）
    pub directives: Vec<DirectiveExportEntry>,
}

/// 导出文件中的指令：缺省值只在手写文件缺字段时生效，导出恒写全字段
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectiveExportEntry {
    /// 展示名
    pub name: String,
    /// 触发文本
    pub trigger_text: String,
    /// 触发拼音（空格分隔），缺省按触发文本自动建议
    #[serde(default)]
    pub trigger_pinyin: String,
    /// 是否启用，缺省开
    #[serde(default = "default_export_enabled")]
    pub enabled: bool,
    /// 事件间隔毫秒，缺省 50
    #[serde(default = "default_export_interval_ms")]
    pub interval_ms: u32,
    /// 拼音容错，缺省 0（关闭）
    #[serde(default)]
    pub tolerance: u32,
    /// 按键事件序列，缺省空；文本模式必须为空
    #[serde(default)]
    pub actions: Vec<DirectiveAction>,
    /// 插入文本：缺省或空串为按键模式；非空为文本模式
    #[serde(default)]
    pub insert_text: Option<String>,
}

/// 导出启用缺省：与新建弹窗缺省一致
pub const fn default_export_enabled() -> bool {
    true
}

/// 导出间隔缺省：与新建弹窗缺省一致
pub const fn default_export_interval_ms() -> u32 {
    50
}

/// 指令导入摘要：成功数 + 跳过数 + 首条 id（前端据此提示并选中查看）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DirectivesImportSummary {
    /// 成功导入数
    pub imported: u32,
    /// 跳过数（空名 / 空触发词 / 重复 / 操作载荷无效）
    pub skipped: u32,
    /// 首条导入 id，无成功时为空
    pub first_id: Option<String>,
}

/// 导入输入校验：文件体积与条目数双封顶；纯函数，可单测
pub fn check_import_limits(size: u64, directives: usize) -> anyhow::Result<()> {
    if size > MAX_IMPORT_BYTES {
        anyhow::bail!("directives file too large: {size} bytes exceeds {MAX_IMPORT_BYTES} limit");
    }
    if directives > MAX_IMPORT_DIRECTIVES {
        anyhow::bail!(
            "directives file has too many entries: {directives} exceeds {MAX_IMPORT_DIRECTIVES} limit"
        );
    }
    Ok(())
}

/// 组装指令导出体：纯函数，可单测往返
pub fn build_directives_export(directives: Vec<DirectiveExportEntry>) -> DirectivesExport {
    DirectivesExport {
        format: DIRECTIVES_EXPORT_FORMAT.to_owned(),
        version: DIRECTIVES_EXPORT_VERSION,
        directives,
    }
}

/// 按 id 导出选中指令到 JSON 文件：未知 id 直接拒绝；返回指令数供提示
pub fn export_directives_to_file(
    app: &tauri::AppHandle,
    ids: &[String],
    path: &str,
) -> anyhow::Result<u32> {
    use anyhow::Context;

    let data = crate::cores::directives::load_data(app);
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(directive) = data.directives.iter().find(|item| &item.id == id) else {
            anyhow::bail!("unknown directive");
        };
        entries.push(DirectiveExportEntry {
            name: directive.name.clone(),
            trigger_text: directive.trigger_text.clone(),
            trigger_pinyin: directive.trigger_pinyin.clone(),
            enabled: directive.enabled,
            interval_ms: directive.interval_ms,
            tolerance: directive.tolerance,
            actions: directive.actions.clone(),
            insert_text: directive.insert_text.clone(),
        });
    }
    let count = entries.len();
    let payload = build_directives_export(entries);
    std::fs::write(
        path,
        serde_json::to_string_pretty(&payload).context("failed to serialize directives export")?,
    )
    .with_context(|| format!("failed to write directives export to {path}"))?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

/// 解析导入文件体：标识 / 版本校验
pub fn parse_directives_export(raw: &str) -> anyhow::Result<DirectivesExport> {
    use anyhow::Context;

    let parsed: DirectivesExport = serde_json::from_str(raw).context("invalid directives file")?;
    if parsed.format != DIRECTIVES_EXPORT_FORMAT {
        anyhow::bail!("unsupported directives file");
    }
    if parsed.version != DIRECTIVES_EXPORT_VERSION {
        anyhow::bail!("unsupported directives file version");
    }
    Ok(parsed)
}

/// 单条导入校验与组装：与新建同口径（非空 / 判重 / 平衡 / 钳制在落盘时做）；
/// 拼音缺省时按触发文本自动建议；失败由调用方计数跳过
pub fn build_imported_directive(
    existing: &[Directive],
    entry: &DirectiveExportEntry,
) -> anyhow::Result<NewDirective> {
    let name = entry.name.trim().to_owned();
    if name.is_empty() {
        anyhow::bail!("directive name must not be empty");
    }
    let trigger_text = entry.trigger_text.trim().to_owned();
    if trigger_text.is_empty() || normalize_trigger_text(&trigger_text).is_empty() {
        anyhow::bail!("directive trigger text must not be empty");
    }
    let pinyin_raw = entry.trigger_pinyin.trim();
    let trigger_pinyin = if pinyin_raw.is_empty() {
        resolve_trigger_pinyin(&trigger_text, None)?
    } else {
        resolve_trigger_pinyin(&trigger_text, Some(pinyin_raw))?
    };
    let insert_text = normalize_insert_text(entry.insert_text.clone());
    check_operation(&entry.actions, insert_text.as_deref())?;
    check_trigger_unique(existing, &trigger_text, None)?;
    check_trigger_pinyin_unique(existing, &trigger_pinyin, None)?;
    Ok(NewDirective {
        name,
        trigger_text,
        trigger_pinyin: Some(trigger_pinyin),
        enabled: entry.enabled,
        interval_ms: entry.interval_ms,
        tolerance: entry.tolerance,
        actions: entry.actions.clone(),
        insert_text,
    })
}

/// 从 JSON 文件导入指令：逐条按新建口径校验，失败跳过；返回摘要供前端提示与选中
pub fn import_directives_from_file(
    app: &tauri::AppHandle,
    path: &str,
) -> anyhow::Result<DirectivesImportSummary> {
    use anyhow::Context;

    // 先看体积再读全量：对话框 `filters` 只防君子，误选大文件直接拒绝不 OOM
    let size = std::fs::metadata(path).map_or(u64::MAX, |meta| meta.len());
    check_import_limits(size, 0)?;
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read directives file {path}"))?;
    let parsed = parse_directives_export(&raw)?;
    check_import_limits(size, parsed.directives.len())?;
    crate::cores::directives::modify(app, |data| {
        let mut imported = 0_u32;
        let mut skipped = 0_u32;
        let mut first_id: Option<String> = None;
        for entry in &parsed.directives {
            let Ok(input) = build_imported_directive(&data.directives, entry) else {
                skipped += 1;
                continue;
            };
            let directive = Directive {
                id: crate::cores::directives::new_directive_id(&data.directives),
                name: input.name,
                trigger_text: input.trigger_text,
                trigger_pinyin: input.trigger_pinyin.unwrap_or_default(),
                enabled: input.enabled,
                interval_ms: clamp_interval_ms(input.interval_ms),
                tolerance: clamp_tolerance(input.tolerance),
                actions: input.actions,
                insert_text: input.insert_text,
            };
            if first_id.is_none() {
                first_id = Some(directive.id.clone());
            }
            data.directives.push(directive);
            imported += 1;
        }
        Ok(DirectivesImportSummary {
            imported,
            skipped,
            first_id,
        })
    })
}

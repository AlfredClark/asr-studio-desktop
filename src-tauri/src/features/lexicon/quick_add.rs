//! 快捷收录：抓取选中文本并批量写入目标分组。

use crate::cores::foreground_io;
use crate::cores::lexicon::{LexiconData, LexiconEntry};
use crate::cores::pinyin_text::suggest_pinyin;

use super::batch::copy_entry_key;
use super::matching::parse_pinyin;
use super::types::QuickLexiconSummary;
use crate::features::output::{
    read_clipboard, restore_clipboard_snapshot, send_copy_keystroke,
    should_restore_clipboard_snapshot, snapshot_clipboard,
};

/// 发复制键前的等待：全局快捷键在按下瞬间触发，用户手指大概率还按着组合键；
/// 立即注入会被残留修饰键污染（目标应用收到 Ctrl+Alt+C 而非 Ctrl+C），先等松开。
/// 快照必须在延时之后，否则延时期间用户自己的复制会被误判为选中文本。
pub(super) const CAPTURE_PRE_DELAY_MS: u64 = 300;
/// 复制键发出后等待剪贴板落定的轮询步长：目标应用处理复制需要时间，一次睡满会拖慢无选中场景
pub(super) const CAPTURE_POLL_MS: u64 = 50;
/// 轮询上限：10 步共 500ms，超时即视为无选中，静默返回
pub(super) const CAPTURE_POLL_ROUNDS: u32 = 10;

/// 抓取当前选中文本：快照剪贴板（文本或图片）→ 发复制键 → 轮询等落定 → 与快照比对；
/// 无选中、剪贴板不可读、发键失败一律返回 `None`（调用方静默返回，不提示）。
/// 成功后按原样恢复快照（文本 / 图片共用判定；恢复前复核仍是本次内容，用户中途复制即让路）。
///
/// 持有进程级前台输入锁并阻塞调用方线程约 800ms（含松开等待与轮询）；
/// 调用方在 `spawn_blocking` 内执行，不占异步运行时。
pub(super) fn capture_selected_text(app: &tauri::AppHandle) -> Option<String> {
    let _guard = foreground_io::lock();
    std::thread::sleep(std::time::Duration::from_millis(CAPTURE_PRE_DELAY_MS));
    let previous = snapshot_clipboard(app);
    if let Err(err) = send_copy_keystroke() {
        log::debug!("quick lexicon copy keystroke failed, skipping: {err:#}");
        return None;
    }
    for _ in 0..CAPTURE_POLL_ROUNDS {
        std::thread::sleep(std::time::Duration::from_millis(CAPTURE_POLL_MS));
        match read_clipboard(app) {
            Some(current)
                if !current.trim().is_empty() && previous.as_text() != Some(current.as_str()) =>
            {
                if read_clipboard(app).as_deref() == Some(current.as_str())
                    && should_restore_clipboard_snapshot(
                        &previous,
                        &current,
                        Some(current.as_str()),
                    )
                    && let Err(err) = restore_clipboard_snapshot(app, &previous)
                {
                    log::warn!("failed to restore clipboard after quick lexicon capture: {err:#}");
                }
                return Some(current);
            }
            _ => {}
        }
    }
    log::debug!("quick lexicon capture timed out, treating as no selection");
    None
}

/// 在内存词库上快捷添加：多行直接整批丢弃；单行按空白切分逐词写入；
/// 目标组判重（词面 + 归一拼音，含本批去重）、空拼音跳过；未知目标组回落全局组。
/// 纯函数，可单测；调用方在 `modify` 事务内执行
pub(super) fn quick_add_text_in(
    data: &mut LexiconData,
    text: &str,
    target_group_id: &str,
) -> QuickLexiconSummary {
    let zero = QuickLexiconSummary {
        added: 0,
        skipped: 0,
        added_texts: Vec::new(),
    };
    if text.contains(['\n', '\r']) {
        return zero;
    }
    let target = if data.groups.iter().any(|group| group.id == target_group_id) {
        target_group_id
    } else {
        crate::cores::lexicon::GLOBAL_GROUP_ID
    };
    let mut seen: std::collections::HashSet<(String, String)> = data
        .entries
        .iter()
        .filter(|entry| entry.group_id == target)
        .map(|entry| copy_entry_key(&entry.text, &entry.pinyin))
        .collect();
    let mut summary = zero;
    for token in text.split_whitespace() {
        let syllables = parse_pinyin(&suggest_pinyin(token));
        if syllables.is_empty() {
            summary.skipped = summary.skipped.saturating_add(1);
            continue;
        }
        let key = (token.to_owned(), syllables.join(" "));
        if !seen.insert(key.clone()) {
            summary.skipped = summary.skipped.saturating_add(1);
            continue;
        }
        data.entries.push(LexiconEntry {
            id: crate::cores::lexicon::new_entry_id(&data.entries),
            group_id: target.to_owned(),
            text: token.to_owned(),
            pinyin: key.1,
            weight: 0,
            enabled: true,
        });
        summary.added = summary.added.saturating_add(1);
        summary.added_texts.push(token.to_owned());
    }
    summary
}

/// 快捷添加单行文本到目标分组：单事务全有或全无；多行、空文本直接返回零值（静默）
pub fn quick_add_entries(
    app: &tauri::AppHandle,
    text: &str,
    target_group_id: &str,
) -> anyhow::Result<QuickLexiconSummary> {
    if text.trim().is_empty() {
        return Ok(QuickLexiconSummary {
            added: 0,
            skipped: 0,
            added_texts: Vec::new(),
        });
    }
    crate::cores::lexicon::modify(app, |data| {
        Ok(quick_add_text_in(data, text, target_group_id))
    })
}

/// 快捷词库一键添加：抓取当前选中文本并写入配置的目标分组；
/// 无选中、多行、全部跳过一律返回零值（调用方静默返回，不提示）；
/// 实际新增时尝试通过浮窗显示收录结果，提醒开关与当前活动态由 indicator 统一把关
pub fn quick_add_selection(app: &tauri::AppHandle) -> anyhow::Result<QuickLexiconSummary> {
    let Some(text) = capture_selected_text(app) else {
        return Ok(QuickLexiconSummary {
            added: 0,
            skipped: 0,
            added_texts: Vec::new(),
        });
    };
    let target = crate::cores::config::load_quick_lexicon_group(app);
    let summary = quick_add_entries(app, &text, &target)?;
    if summary.added > 0 {
        let notice = summary.added_texts.join("、");
        crate::features::indicator::show_quick_lexicon_notice(&notice);
    }
    Ok(summary)
}

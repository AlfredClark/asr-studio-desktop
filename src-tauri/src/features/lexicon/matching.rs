//! 词库匹配：拼音流构建、候选收集、权重仲裁与后处理入口。

use std::sync::{Arc, Mutex, OnceLock};

use crate::cores::lexicon::{LexiconEntry, LexiconGroup};
use crate::cores::pinyin_correction::{self, fold_syllable};
use crate::cores::pinyin_text::char_readings;

use super::types::{AppliedSpan, ResolvedEntry, TextSegment, TextSegmentKind};

pub(super) const SYLLABLE_SEP: char = '\x1f';

/// 规范化单个音节：小写 + `ü` 归一为 `v`（文本侧与词条侧同口径）；
/// 兼容预合成（`ü`）与分解（`u` + 合音符 U+0308）两种写法
pub(super) fn normalize_syllable(raw: &str) -> String {
    let lowered = raw.to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    let mut chars = lowered.chars().peekable();
    while let Some(c) = chars.next() {
        if c == 'ü' {
            out.push('v');
        } else if c == 'u' && chars.peek() == Some(&'\u{308}') {
            chars.next();
            out.push('v');
        } else if c == '\u{308}' {
            out.push('v');
        } else {
            out.push(c);
        }
    }
    out
}

/// 解析词条拼音：按空白切分并规范化，空串逐项丢弃
pub fn parse_pinyin(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .map(normalize_syllable)
        .filter(|syllable| !syllable.is_empty())
        .collect()
}

/// 解析出的生效词条：附带所属分组在分组列表中的序号（越大越靠后，仲裁时优先）；
/// 全局组恒置顶（序号最小），同权重下天然靠后；`order` 为词条在落盘数组中的下标，即添加顺序
pub fn resolve_entries<'a>(
    active_ids: &[String],
    groups: &'a [LexiconGroup],
    entries: &'a [LexiconEntry],
) -> Vec<ResolvedEntry<'a>> {
    let rank_of = |group_id: &str| groups.iter().position(|group| group.id == group_id);
    let mut by_key: std::collections::HashMap<(String, String), (usize, usize, &'a LexiconEntry)> =
        std::collections::HashMap::new();
    for (order, entry) in entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.enabled)
    {
        let Some(rank) = rank_of(&entry.group_id) else {
            continue;
        };
        if !groups[rank].is_global && !active_ids.iter().any(|id| id == &entry.group_id) {
            continue;
        }
        let key = (entry.text.clone(), parse_pinyin(&entry.pinyin).join(" "));
        match by_key.get(&key) {
            Some((old_rank, _, _)) if *old_rank >= rank => {}
            _ => {
                by_key.insert(key, (rank, order, entry));
            }
        }
    }
    by_key
        .into_values()
        .map(|(rank, order, entry)| ResolvedEntry { entry, rank, order })
        .collect()
}

/// 候选来源：原文完全一致（Exact）优先于纠正命中（Corrected）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum MatchKind {
    /// 文本区间与词面完全一致：锁定该区间，不再被纠正改写
    Exact,
    /// 仅拼音（含纠正折叠）命中：按权重等仲裁
    Corrected,
}

/// 单个候选替换：字符字节区间 + 仲裁键
pub(super) struct Candidate<'a> {
    entry: &'a LexiconEntry,
    byte_start: usize,
    byte_end: usize,
    char_start: usize,
    char_end: usize,
    kind: MatchKind,
    weight: i32,
    syllables: usize,
    rank: usize,
    order: usize,
}

/// 音节流与其双向下标：每个有拼音的汉字占一个音节
pub(super) struct SyllableStream {
    /// 连接后的匹配串（` \x1f ` 分隔）
    haystack: String,
    /// 音节下标 → 字符下标
    syllable_chars: Vec<usize>,
    /// 字符下标 → 起始字节偏移（含末尾哨兵 `text.len()`）
    char_byte_offsets: Vec<usize>,
}

/// 构建音节流；无拼音字符直接跳过（对齐不断错）；纠正规则对两侧同折叠
pub(super) fn build_syllable_stream(
    text: &str,
    chars: &[char],
    correction: &std::collections::HashSet<String>,
) -> Option<SyllableStream> {
    // 逐字读音与建议同口径（补丁优先、整词定音）；按字面逐个对位，非汉字自然跳过
    let pairs = char_readings(text);

    let mut char_byte_offsets: Vec<usize> = Vec::with_capacity(chars.len() + 1);
    let mut offset = 0;
    for c in chars {
        char_byte_offsets.push(offset);
        offset += c.len_utf8();
    }
    char_byte_offsets.push(text.len());
    let mut syllables: Vec<String> = Vec::new();
    let mut syllable_chars: Vec<usize> = Vec::new();
    let mut cursor = 0;
    for (c, syllable) in pairs {
        while cursor < chars.len() && chars[cursor] != c {
            cursor += 1;
        }
        if cursor >= chars.len() {
            break;
        }
        let normalized = normalize_syllable(&syllable);
        syllables.push(fold_syllable(&normalized, correction));
        syllable_chars.push(cursor);
        cursor += 1;
    }
    if syllables.is_empty() {
        return None;
    }
    Some(SyllableStream {
        haystack: syllables.join(&SYLLABLE_SEP.to_string()),
        syllable_chars,
        char_byte_offsets,
    })
}

/// 去重后的匹配模板：同拼音不同词面共用一个模板，各自保留候选
pub(super) struct DedupedPatterns {
    /// 模板串（下标即 automaton 的 pattern id）
    patterns: Vec<String>,
    /// 模板下标 → 词条在 `entries` 中的下标
    pattern_entries: Vec<Vec<usize>>,
    /// 模板下标 → 音节数
    pattern_counts: Vec<usize>,
}

/// 词条拼音去重；空拼音词条直接丢弃（写入侧已拒绝，此处兜底）；纠正规则对两侧同折叠
pub(super) fn dedupe_patterns(
    entries: &[ResolvedEntry],
    correction: &std::collections::HashSet<String>,
) -> Option<DedupedPatterns> {
    let mut pattern_entries: Vec<Vec<usize>> = Vec::new();
    let mut pattern_counts: Vec<usize> = Vec::new();
    let mut pattern_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (index, resolved) in entries.iter().enumerate() {
        let parsed = parse_pinyin(&resolved.entry.pinyin);
        if parsed.is_empty() {
            continue;
        }
        let folded: Vec<String> = parsed
            .iter()
            .map(|syllable| fold_syllable(syllable, correction))
            .collect();
        let joined = folded.join(&SYLLABLE_SEP.to_string());
        if let Some(&pattern) = pattern_of.get(&joined) {
            pattern_entries[pattern].push(index);
        } else {
            pattern_of.insert(joined, pattern_entries.len());
            pattern_entries.push(vec![index]);
            pattern_counts.push(parsed.len());
        }
    }
    if pattern_entries.is_empty() {
        return None;
    }
    let mut by_id: Vec<(usize, String)> = pattern_of.into_iter().map(|(s, i)| (i, s)).collect();
    by_id.sort_unstable_by_key(|(id, _)| *id);
    Some(DedupedPatterns {
        patterns: by_id.into_iter().map(|(_, s)| s).collect(),
        pattern_entries,
        pattern_counts,
    })
}

/// 收集全部候选替换：自动机多模式命中 → 音节区间换算字符字节区间 →
/// 原文一致记为 Exact（锁定区间），其余记为 Corrected
pub(super) fn collect_candidates<'a>(
    stream: &SyllableStream,
    automaton: &aho_corasick::AhoCorasick,
    deduped: &DedupedPatterns,
    entries: &[ResolvedEntry<'a>],
    text: &str,
) -> Vec<Candidate<'a>> {
    let mut candidates: Vec<Candidate> = Vec::new();
    for mat in automaton.find_overlapping_iter(&stream.haystack) {
        let pattern = mat.pattern().as_usize();
        let syllable_start = stream.haystack[..mat.start()].matches(SYLLABLE_SEP).count();
        let syllable_end = syllable_start + deduped.pattern_counts[pattern];
        if syllable_end > stream.syllable_chars.len() {
            continue;
        }
        let char_start = stream.syllable_chars[syllable_start];
        let char_end = stream.syllable_chars[syllable_end - 1];
        let byte_start = stream.char_byte_offsets[char_start];
        let byte_end = stream.char_byte_offsets[char_end + 1];
        for &index in &deduped.pattern_entries[pattern] {
            let resolved = &entries[index];
            let entry = resolved.entry;
            // 命中且原文一致：Exact，锁定该区间而非跳过
            let kind = if text.get(byte_start..byte_end) == Some(entry.text.as_str()) {
                MatchKind::Exact
            } else {
                MatchKind::Corrected
            };
            candidates.push(Candidate {
                entry,
                byte_start,
                byte_end,
                char_start,
                // `char_end` 为闭区间末下标，转开区间供片段构建使用
                char_end: char_end + 1,
                kind,
                weight: entry.weight,
                syllables: deduped.pattern_counts[pattern],
                rank: resolved.rank,
                order: resolved.order,
            });
        }
    }
    candidates
}

/// 仲裁并落子：完全一致优先 → 权重降序 → 分组顺序降序（越靠后越优先，
/// 全局恒置顶故天然靠后）→ 音节长度降序 → 添加顺序升序；
/// 重叠区间只保留首个接受者，Exact 天然压制重叠的 Corrected。
/// 返回拼好的文本与已接受替换的字符区间（原文一致的命中不产生区间）。
pub(super) fn apply_replacements(
    text: &str,
    mut candidates: Vec<Candidate>,
) -> (String, Vec<AppliedSpan>) {
    candidates.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| right.weight.cmp(&left.weight))
            .then_with(|| right.rank.cmp(&left.rank))
            .then_with(|| right.syllables.cmp(&left.syllables))
            .then_with(|| left.order.cmp(&right.order))
    });
    let mut accepted: Vec<(usize, usize)> = Vec::new();
    let mut spans: Vec<AppliedSpan> = Vec::new();
    let mut replacements: Vec<(usize, usize, &str)> = Vec::new();
    for candidate in &candidates {
        if accepted
            .iter()
            .any(|(start, end)| candidate.byte_start < *end && *start < candidate.byte_end)
        {
            continue;
        }
        accepted.push((candidate.byte_start, candidate.byte_end));
        // 原文一致的命中只占位锁定，不产生替换区间
        if candidate.kind == MatchKind::Corrected {
            spans.push(AppliedSpan {
                char_start: candidate.char_start,
                char_end: candidate.char_end,
                original: text[candidate.byte_start..candidate.byte_end].to_owned(),
                replacement: candidate.entry.text.clone(),
            });
        }
        replacements.push((
            candidate.byte_start,
            candidate.byte_end,
            candidate.entry.text.as_str(),
        ));
    }
    if replacements.is_empty() {
        return (text.to_owned(), spans);
    }
    replacements.sort_unstable_by_key(|(start, _, _)| *start);
    spans.sort_unstable_by_key(|span| span.char_start);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end, replacement) in replacements {
        out.push_str(&text[cursor..start]);
        out.push_str(replacement);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    (out, spans)
}

/// 取原文相对替换文的变化中段：裁掉首尾公共字，仅保留真正变化的字符做删除线；
/// 替换文保持完整加粗。原文与替换文不等时中段恒非空
pub(super) fn trim_changed_middle<'a>(original: &'a str, replacement: &str) -> &'a str {
    let orig: Vec<char> = original.chars().collect();
    let repl: Vec<char> = replacement.chars().collect();
    let mut prefix = 0;
    while prefix < orig.len() && prefix < repl.len() && orig[prefix] == repl[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < orig.len() - prefix
        && suffix < repl.len() - prefix
        && orig[orig.len() - 1 - suffix] == repl[repl.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let end = orig.len() - suffix;
    let byte_start = original
        .char_indices()
        .nth(prefix)
        .map_or(original.len(), |(index, _)| index);
    let byte_end = original
        .char_indices()
        .nth(end)
        .map_or(original.len(), |(index, _)| index);
    &original[byte_start..byte_end]
}

/// 由原文与已接受替换区间构建展示片段：未改动原文、被替换原文（仅变化中段）、
/// 替换后全文（完整加粗）交错排列
pub fn build_segments(raw: &str, spans: &[AppliedSpan]) -> Vec<TextSegment> {
    let chars: Vec<char> = raw.chars().collect();
    let mut segments = Vec::new();
    let mut cursor = 0;
    for span in spans {
        if span.char_start > cursor {
            segments.push(TextSegment {
                kind: TextSegmentKind::Unchanged,
                text: chars[cursor..span.char_start].iter().collect(),
            });
        }
        let changed = trim_changed_middle(&span.original, &span.replacement);
        if !changed.is_empty() {
            segments.push(TextSegment {
                kind: TextSegmentKind::Original,
                text: changed.to_owned(),
            });
        }
        segments.push(TextSegment {
            kind: TextSegmentKind::Replacement,
            text: span.replacement.clone(),
        });
        cursor = span.char_end;
    }
    if cursor < chars.len() {
        segments.push(TextSegment {
            kind: TextSegmentKind::Unchanged,
            text: chars[cursor..].iter().collect(),
        });
    }
    segments
}

/// 匹配器缓存：自动机编译是转写热路径最贵一步，按词条指纹复用；
/// 指纹覆盖分组/词面/拼音/权重/序号/添加顺序，命中即跳过重建，未命中重建并覆盖
pub(super) struct CachedMatcher {
    fingerprint: u64,
    automaton: aho_corasick::AhoCorasick,
    deduped: DedupedPatterns,
    /// owned 词条：缓存的匹配视图借用自此，跨转写调用保持稳定
    entries: Vec<LexiconEntry>,
    ranks: Vec<usize>,
    orders: Vec<usize>,
}

/// 匹配器缓存锁：存 `Arc` 使命中后克隆即解锁，匹配主体无锁运行，构建才持锁
pub(super) fn matcher_cache_lock() -> &'static Mutex<Option<Arc<CachedMatcher>>> {
    static CACHE: OnceLock<Mutex<Option<Arc<CachedMatcher>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// 取缓存锁；锁毒化时记日志后继续（读多写少，半写风险低）
pub(super) fn lock_matcher_cache() -> std::sync::MutexGuard<'static, Option<Arc<CachedMatcher>>> {
    matcher_cache_lock().lock().unwrap_or_else(|poison| {
        log::error!("lexicon matcher cache lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 词条指纹：排序后哈希，与 `resolve_entries` 经 `HashMap` 汇出的 nondeterministic 顺序无关
pub(super) fn fingerprint_entries(entries: &[ResolvedEntry]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut keys: Vec<(&str, &str, &str, i32, usize, usize)> = entries
        .iter()
        .map(|resolved| {
            (
                resolved.entry.group_id.as_str(),
                resolved.entry.text.as_str(),
                resolved.entry.pinyin.as_str(),
                resolved.entry.weight,
                resolved.rank,
                resolved.order,
            )
        })
        .collect();
    keys.sort_unstable();
    let mut hasher = DefaultHasher::new();
    hasher.write_usize(keys.len());
    for key in &keys {
        key.hash(&mut hasher);
    }
    hasher.finish()
}

/// 带展示片段的后处理：缓存命中跳过自动机重建；构建失败回落原文；
/// 返回拼好的文本与替换片段，无替换时片段为空
pub fn apply_detailed(
    text: &str,
    entries: &[ResolvedEntry],
    correction: &std::collections::HashSet<String>,
) -> (String, Vec<TextSegment>) {
    if entries.is_empty() {
        return (text.to_owned(), Vec::new());
    }
    let fingerprint =
        fingerprint_entries(entries).wrapping_add(pinyin_correction::fingerprint_rules(correction));
    // 未命中即构建并覆盖，命中克隆 `Arc` 后立即解锁：匹配主体无锁运行
    let cached: Arc<CachedMatcher> = {
        let mut guard = lock_matcher_cache();
        if guard
            .as_ref()
            .is_none_or(|cached| cached.fingerprint != fingerprint)
        {
            let owned: Vec<(LexiconEntry, usize, usize)> = entries
                .iter()
                .map(|resolved| (resolved.entry.clone(), resolved.rank, resolved.order))
                .collect();
            let rebuilt: Vec<ResolvedEntry> = owned
                .iter()
                .map(|(entry, rank, order)| ResolvedEntry {
                    entry,
                    rank: *rank,
                    order: *order,
                })
                .collect();
            let Some(deduped) = dedupe_patterns(&rebuilt, correction) else {
                return (text.to_owned(), Vec::new());
            };
            let automaton = match aho_corasick::AhoCorasick::new(&deduped.patterns) {
                Ok(automaton) => automaton,
                Err(err) => {
                    log::warn!("lexicon automaton build failed, skipping post-processing: {err:#}");
                    return (text.to_owned(), Vec::new());
                }
            };
            let mut cached_entries = Vec::with_capacity(owned.len());
            let mut cached_ranks = Vec::with_capacity(owned.len());
            let mut cached_orders = Vec::with_capacity(owned.len());
            for (entry, rank, order) in owned {
                cached_entries.push(entry);
                cached_ranks.push(rank);
                cached_orders.push(order);
            }
            *guard = Some(Arc::new(CachedMatcher {
                fingerprint,
                automaton,
                deduped,
                entries: cached_entries,
                ranks: cached_ranks,
                orders: cached_orders,
            }));
        }
        guard.as_ref().expect("matcher cached above").clone()
    };
    let resolved: Vec<ResolvedEntry> = cached
        .entries
        .iter()
        .zip(cached.ranks.iter())
        .zip(cached.orders.iter())
        .map(|((entry, rank), order)| ResolvedEntry {
            entry,
            rank: *rank,
            order: *order,
        })
        .collect();
    let chars: Vec<char> = text.chars().collect();
    let Some(stream) = build_syllable_stream(text, &chars, correction) else {
        return (text.to_owned(), Vec::new());
    };
    let candidates =
        collect_candidates(&stream, &cached.automaton, &cached.deduped, &resolved, text);
    let (out, spans) = apply_replacements(text, candidates);
    (out, build_segments(text, &spans))
}

/// 识别纠正是否生效：总开关开、识别应用开、且有选中规则
pub(super) const fn recognition_correction_enabled(
    enabled: bool,
    apply_recognition: bool,
    rules: &[String],
) -> bool {
    enabled && apply_recognition && !rules.is_empty()
}

/// 对识别文本应用生效词库（含拼音纠正）：空词库直接原文返回；调用方为转写命令。
/// 返回处理后文本与替换片段，无替换时片段为空
pub fn apply_lexicon_detailed(app: &tauri::AppHandle, text: &str) -> (String, Vec<TextSegment>) {
    if text.is_empty() {
        return (text.to_owned(), Vec::new());
    }
    // 生效分组与纠正开关走单键读取，转写热路径不拉全量配置
    let active = crate::cores::config::load_active_lexicon_groups(app);
    let data = crate::cores::lexicon::load_data(app);
    let resolved = resolve_entries(&active, &data.groups, &data.entries);
    if resolved.is_empty() {
        return (text.to_owned(), Vec::new());
    }
    let enabled = crate::cores::config::load_pinyin_correction_enabled(app);
    let apply_recognition = crate::cores::config::load_pinyin_correction_apply_recognition(app);
    let rules = crate::cores::config::load_pinyin_correction_rules(app);
    if !recognition_correction_enabled(enabled, apply_recognition, &rules) {
        return apply_detailed(text, &resolved, &std::collections::HashSet::new());
    }
    let correction = pinyin_correction::enabled_set(&rules);
    apply_detailed(text, &resolved, &correction)
}

//! 词面读音与拼音建议：词语优先最长匹配（多音字按词定音），人工补丁优先于整词匹配。
//!
//! 通用能力放在 `cores`：词库与指令建议共用同一口径，存量拼音迁移也需复算旧建议值。
//! `char_readings` 同时服务识别文本读音与词条/指令建议，改动补丁会影响两侧。

/// 读音补丁：词典数据勘误或常见歧义的人工裁决，优先于整词匹配；
/// 读音为空格连接的无声调音节，字数必须与音节数一致（有单测锁死）
pub const PINYIN_WORD_PATCH: &[(&str, &str)] = &[
    // “一行”作量词读 hang（一行诗/字）；作行列讲读 xing（一行人），后者罕见，按常用裁决
    ("一行", "yi hang"),
    // “单”作姓氏读 shan 会污染常见标点名称，按单数/单个读 dan
    ("单引号", "dan yin hao"),
    ("单书名号", "dan shu ming hao"),
];

/// 补丁引入前的旧表：仅用于存量词库 / 指令拼音的幂等迁移比对
const LEGACY_PINYIN_WORD_PATCH: &[(&str, &str)] = &[("一行", "yi hang")];

/// 补丁最长匹配：返回匹配词的字节长度与读音
fn match_patch<'a>(rest: &str, patch: &'a [(&str, &str)]) -> Option<(usize, &'a str)> {
    let mut best: Option<(usize, &'a str)> = None;
    for (word, reading) in patch {
        if rest.starts_with(word) && best.is_none_or(|(len, _)| word.len() > len) {
            best = Some((word.len(), reading));
        }
    }
    best
}

/// 整词匹配片段转逐字读音
fn convert_gap(gap: &str, pairs: &mut Vec<(char, String)>) {
    if gap.is_empty() {
        return;
    }
    let converted = pinyin::Converter::new(gap)
        .without_tone()
        .only_hans()
        .no_punctuation()
        .convert();
    let tokens: Vec<String> = converted.iter().collect();
    for (word, token) in converted.into_iter().zip(tokens) {
        pairs.extend(split_word_reading(&word.text, &token));
    }
}

/// 词读音按字拆分：字数与音节数一致时逐字配对；不一致时（如儿化）回落逐字首选音
fn split_word_reading(word: &str, token: &str) -> Vec<(char, String)> {
    let wchars: Vec<char> = word.chars().collect();
    let syllables: Vec<&str> = token.split_whitespace().collect();
    if wchars.len() == syllables.len() {
        return wchars
            .into_iter()
            .zip(syllables)
            .map(|(c, s)| (c, s.to_owned()))
            .collect();
    }
    let fallback = pinyin::Pinyin::chars(word).without_tone();
    let readings: Vec<String> = fallback.iter().collect();
    fallback
        .into_iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let mut item_chars = item.text.chars();
            match (item_chars.next(), item_chars.next()) {
                (Some(c), None) => readings.get(index).map(|reading| (c, reading.clone())),
                _ => None,
            }
        })
        .collect()
}

/// 逐字读音：补丁词优先最长匹配，其余片段走整词匹配；非汉字无读音
fn char_readings_with_patch(text: &str, patch: &[(&str, &str)]) -> Vec<(char, String)> {
    let mut pairs = Vec::new();
    let mut gap = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some((len, reading)) = match_patch(rest, patch) {
            convert_gap(&gap, &mut pairs);
            gap.clear();
            let (head, tail) = rest.split_at(len);
            pairs.extend(
                head.chars()
                    .zip(reading.split_whitespace().map(str::to_owned)),
            );
            rest = tail;
        } else {
            let c = rest.chars().next().expect("non-empty str has a first char");
            gap.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    convert_gap(&gap, &mut pairs);
    pairs
}

/// 逐字读音：补丁优先最长匹配，其余片段走整词匹配；非汉字无读音
pub fn char_readings(text: &str) -> Vec<(char, String)> {
    char_readings_with_patch(text, PINYIN_WORD_PATCH)
}

/// 为词面建议拼音：词语优先最长匹配（多音字按词定音），无声调空格连接，非汉字跳过
pub fn suggest_pinyin(text: &str) -> String {
    char_readings(text)
        .into_iter()
        .map(|(_, syllable)| syllable)
        .collect::<Vec<_>>()
        .join(" ")
}

/// 旧版拼音建议：使用补丁引入前的表，仅用于存量拼音迁移比对
fn legacy_suggest_pinyin(text: &str) -> String {
    char_readings_with_patch(text, LEGACY_PINYIN_WORD_PATCH)
        .into_iter()
        .map(|(_, syllable)| syllable)
        .collect::<Vec<_>>()
        .join(" ")
}

/// 存量拼音升级判定：仅当落盘拼音等于旧建议值且新建议已变化时返回新建议；
/// 手改过的拼音（不等于旧建议）原样保留，迁移可重复执行（幂等）
pub fn upgraded_suggestion(text: &str, stored: &str) -> Option<String> {
    let stored_norm = stored.split_whitespace().collect::<Vec<_>>().join(" ");
    let legacy = legacy_suggest_pinyin(text);
    if stored_norm != legacy {
        return None;
    }
    let current = suggest_pinyin(text);
    (current != legacy).then_some(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_entries_align_chars_to_syllables() {
        for (word, reading) in PINYIN_WORD_PATCH {
            assert_eq!(
                word.chars().count(),
                reading.split_whitespace().count(),
                "patch entry {word:?} misaligned",
            );
        }
    }

    #[test]
    fn quote_marks_use_dan_reading() {
        assert_eq!(suggest_pinyin("单引号"), "dan yin hao");
        assert_eq!(suggest_pinyin("单书名号"), "dan shu ming hao");
        assert_eq!(suggest_pinyin("打开单引号"), "da kai dan yin hao");
        // 旧建议受姓氏读音影响读成 shan，迁移需据此识别存量
        assert_eq!(legacy_suggest_pinyin("单引号"), "shan yin hao");
        assert_eq!(legacy_suggest_pinyin("单书名号"), "shan shu ming hao");
    }

    #[test]
    fn upgraded_suggestion_only_rewrites_matching_legacy_value() {
        assert_eq!(
            upgraded_suggestion("单引号", "shan  yin hao"),
            Some("dan yin hao".to_owned())
        );
        assert_eq!(upgraded_suggestion("单引号", "dan yin hao"), None);
        assert_eq!(upgraded_suggestion("单引号", "shou dong"), None);
        // 未受补丁影响的词不存在升级
        assert_eq!(upgraded_suggestion("你好", "ni hao"), None);
        // 文本包含补丁词同样按旧建议整体比对
        assert_eq!(
            upgraded_suggestion("插入单引号", "cha ru shan yin hao"),
            Some("cha ru dan yin hao".to_owned())
        );
    }
}

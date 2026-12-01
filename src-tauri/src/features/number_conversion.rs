//! 数字转换后处理：识别文本中数字的阿拉伯数字与中文大小写互转。
//!
//! 手写映射，不引入第三方依赖：展示 `segments` 需要字符级替换区间，
//! 且数字区间须与词库 `Replacement` 区互斥（词库已定稿处跳过），
//! 整串转换库给不出区间；财务大写与 `两/廿/卅` 口径亦需与识别场景对齐。
//! 转换只走语音后处理（`transcribe_file`），指令 `raw` 通道保持原文用于拼音匹配。

use crate::cores::config::NumberConversion;
use crate::features::lexicon::{AppliedSpan, TextSegment, TextSegmentKind, build_segments};

/// 数字替换区间：字符下标（`build_segments` 同口径），供片段构建用
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberSpan {
    /// 起始字符下标（含）
    pub char_start: usize,
    /// 结束字符下标（不含）
    pub char_end: usize,
    /// 被替换的原文
    pub original: String,
    /// 替换后的文本
    pub replacement: String,
}

/// 中文数字值：小写与大写同值（`两` 作 2）
const fn chinese_digit_value(c: char) -> Option<u32> {
    match c {
        '零' => Some(0),
        '一' | '壹' => Some(1),
        '二' | '两' | '贰' => Some(2),
        '三' | '叁' => Some(3),
        '四' | '肆' => Some(4),
        '五' | '伍' => Some(5),
        '六' | '陆' => Some(6),
        '七' | '柒' => Some(7),
        '八' | '捌' => Some(8),
        '九' | '玖' => Some(9),
        _ => None,
    }
}

/// 中文数位值：大小写同值，繁体 `萬/億` 一并收敛
const fn chinese_unit_value(c: char) -> Option<i128> {
    match c {
        '十' | '拾' => Some(10),
        '百' | '佰' => Some(100),
        '千' | '仟' => Some(1_000),
        '万' | '萬' => Some(10_000),
        '亿' | '億' => Some(100_000_000),
        '兆' => Some(1_000_000_000_000),
        _ => None,
    }
}

/// 大写独有字：转小写时按此找待转区间
const fn map_upper_to_lower(c: char) -> Option<char> {
    match c {
        '壹' => Some('一'),
        '贰' => Some('二'),
        '叁' => Some('三'),
        '肆' => Some('四'),
        '伍' => Some('五'),
        '陆' => Some('六'),
        '柒' => Some('七'),
        '捌' => Some('八'),
        '玖' => Some('九'),
        '拾' => Some('十'),
        '佰' => Some('百'),
        '仟' => Some('千'),
        _ => None,
    }
}

/// 小写转大写单字映射：共享字（`万亿兆零点`）与大写字返回 `None` 保持原样；
/// `廿/卅` 为一字多音节，由调用方整串展开
const fn map_lower_to_upper(c: char) -> Option<char> {
    match c {
        '一' => Some('壹'),
        '二' | '两' => Some('贰'),
        '三' => Some('叁'),
        '四' => Some('肆'),
        '五' => Some('伍'),
        '六' => Some('陆'),
        '七' => Some('柒'),
        '八' => Some('捌'),
        '九' => Some('玖'),
        '十' => Some('拾'),
        '百' => Some('佰'),
        '千' => Some('仟'),
        _ => None,
    }
}

/// 中文字符是否可能为数字成分：转阿拉伯（`digits`）模式的扫描集
const fn is_digits_mode_char(c: char) -> bool {
    chinese_digit_value(c).is_some()
        || chinese_unit_value(c).is_some()
        || matches!(c, '点' | '廿' | '卅' | '负')
}

/// 中文字符是否可能为小写数字成分：转大写模式的扫描集（含大写字，直通保留）
const fn is_lower_number_char(c: char) -> bool {
    chinese_digit_value(c).is_some()
        || chinese_unit_value(c).is_some()
        || matches!(c, '点' | '廿' | '卅')
}

/// 解析中文整数：无单位时按字逐位直译（`一二三` → 123），有单位时按节权展开；
/// `廿/卅` 调用前已展开为 `二十/三十`
fn parse_chinese_integer(chars: &[char]) -> Option<i128> {
    if chars.is_empty() {
        return None;
    }
    if !chars.iter().any(|c| chinese_unit_value(*c).is_some()) {
        let mut out = String::with_capacity(chars.len());
        for c in chars {
            out.push(char::from_digit(chinese_digit_value(*c)?, 10)?);
        }
        return out.parse::<i128>().ok();
    }
    let mut total: i128 = 0;
    let mut section: i128 = 0;
    let mut num: i128 = 0;
    let mut has_num = false;
    for c in chars {
        if let Some(digit) = chinese_digit_value(*c) {
            num = i128::from(digit);
            has_num = true;
            continue;
        }
        let unit = chinese_unit_value(*c)?;
        if unit >= 10_000 {
            let base = if has_num || section != 0 {
                section.checked_add(num)?
            } else {
                1
            };
            total = total.checked_add(base.checked_mul(unit)?)?;
            section = 0;
        } else {
            let head = if has_num { num } else { 1 };
            section = section.checked_add(head.checked_mul(unit)?)?;
        }
        num = 0;
        has_num = false;
    }
    total.checked_add(section)?.checked_add(num)
}

/// 解析中文数字串为阿拉伯字符串：大小写兼容，支持负号与小数点；
/// 非法（空串、孤点、多点、单位错位）返回 `None`，调用方保留原文
pub fn parse_chinese_number(token: &str) -> Option<String> {
    let (negative, rest) = token
        .strip_prefix('-')
        .or_else(|| token.strip_prefix('负'))
        .map_or((false, token), |rest| (true, rest));
    let normalized = rest.replace('廿', "二十").replace('卅', "三十");
    let mut parts = normalized.split('点');
    let int_part = parts.next()?;
    let frac_part = parts.next();
    if parts.next().is_some() || int_part.is_empty() {
        return None;
    }
    let value = parse_chinese_integer(&int_part.chars().collect::<Vec<_>>())?;
    let mut out = if negative && value != 0 {
        format!("-{value}")
    } else {
        value.to_string()
    };
    if let Some(frac) = frac_part {
        if frac.is_empty() {
            return None;
        }
        let mut digits = String::with_capacity(frac.len());
        for c in frac.chars() {
            digits.push(char::from_digit(chinese_digit_value(c)?, 10)?);
        }
        out.push('.');
        out.push_str(&digits);
    }
    Some(out)
}

/// 阿拉伯小写数字表
const LOWER_DIGIT_CHARS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
/// 阿拉伯大写数字表（财务体）
const UPPER_DIGIT_CHARS: [char; 10] = ['零', '壹', '贰', '叁', '肆', '伍', '陆', '柒', '捌', '玖'];
/// 四位节内小单位：下标 0=千、1=百、2=十
const LOWER_SMALL_UNITS: [char; 3] = ['千', '百', '十'];
/// 四位节内小单位（大写）
const UPPER_SMALL_UNITS: [char; 3] = ['仟', '佰', '拾'];
/// 万进位大单位：下标即节序号（0 为个节，无单位）
const BIG_UNITS: [char; 6] = ['\0', '万', '亿', '兆', '京', '垓'];

/// 四位节转中文：节内零只保留一个，后续节首不足千由调用方补零
fn format_four(group: u16, digits: &[char; 10], small_units: &[char; 3]) -> String {
    let places = [
        group / 1000,
        (group / 100) % 10,
        (group / 10) % 10,
        group % 10,
    ];
    let mut out = String::new();
    let mut started = false;
    let mut zero_pending = false;
    for (index, value) in places.iter().enumerate() {
        if *value == 0 {
            if started {
                zero_pending = true;
            }
            continue;
        }
        if zero_pending {
            out.push('零');
            zero_pending = false;
        }
        out.push(digits[usize::from(*value)]);
        if index < 3 {
            out.push(small_units[index]);
        }
        started = true;
    }
    out
}

/// 阿拉伯整数转中文：万进分组，节间按需补零；超大（超 `垓`）返回 `None` 保留原文
fn format_integer(value: i128, upper: bool) -> Option<String> {
    if value == 0 {
        return Some("零".to_owned());
    }
    let mut rest = value.checked_abs()?;
    let mut groups: Vec<u16> = Vec::new();
    while rest > 0 {
        groups.push(u16::try_from(rest % 10_000).ok()?);
        rest /= 10_000;
    }
    if groups.len() > BIG_UNITS.len() {
        return None;
    }
    let digits = if upper {
        &UPPER_DIGIT_CHARS
    } else {
        &LOWER_DIGIT_CHARS
    };
    let small_units = if upper {
        &UPPER_SMALL_UNITS
    } else {
        &LOWER_SMALL_UNITS
    };
    let mut out = String::new();
    let mut first = true;
    let mut zero_pending = false;
    for (index, group) in groups.iter().enumerate().rev() {
        if *group == 0 {
            zero_pending = true;
            continue;
        }
        if !first && (zero_pending || *group < 1000) {
            out.push('零');
        }
        zero_pending = false;
        first = false;
        out.push_str(&format_four(*group, digits, small_units));
        if index > 0 {
            out.push(BIG_UNITS[index]);
        }
    }
    // 最高节首的 `一十` 省略 `一`：`十万` 而非 `一十万`，大写同理
    if let Some(rest) = out.strip_prefix("一十") {
        out = format!("十{rest}");
    } else if let Some(rest) = out.strip_prefix("壹拾") {
        out = format!("拾{rest}");
    }
    if value < 0 {
        out = format!("负{out}");
    }
    Some(out)
}

/// 阿拉伯数字串转中文：整数按万进展开，小数逐位直译；非法返回 `None`
pub fn format_arabic_token(token: &str, upper: bool) -> Option<String> {
    let (negative, rest) = token
        .strip_prefix('-')
        .or_else(|| token.strip_prefix('负'))
        .map_or((false, token), |rest| (true, rest));
    let mut parts = rest.split('.');
    let int_part = parts.next()?;
    let frac_part = parts.next();
    if parts.next().is_some()
        || int_part.is_empty()
        || !int_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let value: i128 = int_part.parse().ok()?;
    let signed = if negative {
        value.checked_neg()?
    } else {
        value
    };
    let mut out = format_integer(signed, upper)?;
    if let Some(frac) = frac_part {
        if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let table = if upper {
            &UPPER_DIGIT_CHARS
        } else {
            &LOWER_DIGIT_CHARS
        };
        out.push('点');
        for byte in frac.bytes() {
            out.push(table[usize::from(byte - b'0')]);
        }
    }
    Some(out)
}

/// 小写数字串整串转大写：`廿/卅` 展开为双字，其余单字映射
fn map_run_to_upper(run: &str) -> String {
    let mut out = String::with_capacity(run.len());
    for c in run.chars() {
        match c {
            '廿' => out.push_str("贰拾"),
            '卅' => out.push_str("叁拾"),
            _ => out.push(map_lower_to_upper(c).unwrap_or(c)),
        }
    }
    out
}

/// 扫描阿拉伯数字串：可选前导负号（区间写法 `3-5` 的连字符不算符号）+ 整数 + 可选小数
fn find_ascii_spans(chars: &[char], upper: bool) -> Vec<NumberSpan> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        let is_sign = (c == '-' || c == '负')
            && chars.get(index + 1).is_some_and(char::is_ascii_digit)
            && (index == 0 || !chars[index - 1].is_ascii_digit());
        if !c.is_ascii_digit() && !is_sign {
            index += 1;
            continue;
        }
        let start = index;
        if is_sign {
            index += 1;
        }
        while index < chars.len() && chars[index].is_ascii_digit() {
            index += 1;
        }
        if chars.get(index) == Some(&'.') && chars.get(index + 1).is_some_and(char::is_ascii_digit)
        {
            index += 1;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
        }
        let original: String = chars[start..index].iter().collect();
        if let Some(replacement) = format_arabic_token(&original, upper)
            && replacement != original
        {
            spans.push(NumberSpan {
                char_start: start,
                char_end: index,
                original,
                replacement,
            });
        }
    }
    spans
}

/// 按模式扫描数字区间：字符下标计，升序无重叠
pub fn find_number_spans(text: &str, mode: NumberConversion) -> Vec<NumberSpan> {
    if mode == NumberConversion::Off || text.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    match mode {
        NumberConversion::Off => Vec::new(),
        NumberConversion::Digits => {
            let mut spans = Vec::new();
            let mut index = 0;
            while index < chars.len() {
                if !is_digits_mode_char(chars[index]) {
                    index += 1;
                    continue;
                }
                let start = index;
                while index < chars.len() && is_digits_mode_char(chars[index]) {
                    index += 1;
                }
                let original: String = chars[start..index].iter().collect();
                if let Some(replacement) = parse_chinese_number(&original)
                    && replacement != original
                {
                    spans.push(NumberSpan {
                        char_start: start,
                        char_end: index,
                        original,
                        replacement,
                    });
                }
            }
            spans
        }
        NumberConversion::ChineseLower => {
            let mut spans = find_ascii_spans(&chars, false);
            let mut index = 0;
            while index < chars.len() {
                if map_upper_to_lower(chars[index]).is_none() {
                    index += 1;
                    continue;
                }
                let start = index;
                while index < chars.len() && map_upper_to_lower(chars[index]).is_some() {
                    index += 1;
                }
                let original: String = chars[start..index].iter().collect();
                let replacement: String = original.chars().filter_map(map_upper_to_lower).collect();
                spans.push(NumberSpan {
                    char_start: start,
                    char_end: index,
                    original,
                    replacement,
                });
            }
            spans.sort_by_key(|span| span.char_start);
            spans
        }
        NumberConversion::ChineseUpper => {
            let mut spans = find_ascii_spans(&chars, true);
            let mut index = 0;
            while index < chars.len() {
                if !is_lower_number_char(chars[index]) {
                    index += 1;
                    continue;
                }
                let start = index;
                while index < chars.len() && is_lower_number_char(chars[index]) {
                    index += 1;
                }
                let original: String = chars[start..index].iter().collect();
                let replacement = map_run_to_upper(&original);
                if replacement != original {
                    spans.push(NumberSpan {
                        char_start: start,
                        char_end: index,
                        original,
                        replacement,
                    });
                }
            }
            spans.sort_by_key(|span| span.char_start);
            spans
        }
    }
}

/// 把区间应用到字符串：区间升序无重叠，调用方保证
fn apply_spans(base: &str, spans: &[NumberSpan]) -> String {
    let chars: Vec<char> = base.chars().collect();
    let mut out = String::with_capacity(base.len());
    let mut cursor = 0;
    for span in spans {
        out.extend(chars[cursor..span.char_start].iter());
        out.push_str(&span.replacement);
        cursor = span.char_end;
    }
    out.extend(chars[cursor..].iter());
    out
}

/// 数字转换落到展示片段：只改词库未动过的 `Unchanged` 区，词库 `Replacement` 区已定稿跳过；
/// 无数字命中时原样返回，避免空转重建片段
pub fn apply_number_detailed(
    text: &str,
    segments: Vec<TextSegment>,
    mode: NumberConversion,
) -> (String, Vec<TextSegment>) {
    if mode == NumberConversion::Off || text.is_empty() {
        return (text.to_owned(), segments);
    }
    if segments.is_empty() {
        let spans = find_number_spans(text, mode);
        if spans.is_empty() {
            return (text.to_owned(), Vec::new());
        }
        let applied: Vec<AppliedSpan> = spans
            .iter()
            .map(|span| AppliedSpan {
                char_start: span.char_start,
                char_end: span.char_end,
                original: span.original.clone(),
                replacement: span.replacement.clone(),
            })
            .collect();
        let out = apply_spans(text, &spans);
        return (out, build_segments(text, &applied));
    }
    let mut out = String::with_capacity(text.len());
    let mut merged: Vec<TextSegment> = Vec::with_capacity(segments.len());
    for segment in segments {
        if segment.kind != TextSegmentKind::Unchanged {
            if segment.kind == TextSegmentKind::Replacement {
                out.push_str(&segment.text);
            }
            merged.push(segment);
            continue;
        }
        let spans = find_number_spans(&segment.text, mode);
        if spans.is_empty() {
            out.push_str(&segment.text);
            merged.push(segment);
            continue;
        }
        let applied: Vec<AppliedSpan> = spans
            .iter()
            .map(|span| AppliedSpan {
                char_start: span.char_start,
                char_end: span.char_end,
                original: span.original.clone(),
                replacement: span.replacement.clone(),
            })
            .collect();
        out.push_str(&apply_spans(&segment.text, &spans));
        merged.extend(build_segments(&segment.text, &applied));
    }
    (out, merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_converts_common_magnitudes() {
        for (raw, expected) in [
            ("一百二十三", "123"),
            ("三千零五", "3005"),
            ("一千万", "10000000"),
            ("一亿二千万", "120000000"),
            ("十", "10"),
            ("十二", "12"),
            ("二十", "20"),
            ("一百", "100"),
            ("两", "2"),
            ("壹佰贰拾", "120"),
            ("负三", "-3"),
            ("十二点五", "12.5"),
            ("三点一四", "3.14"),
            ("廿五", "25"),
        ] {
            assert_eq!(
                parse_chinese_number(raw),
                Some(expected.to_owned()),
                "{raw}"
            );
        }
        // 句子级：数字前后缀保留，只换数字本身
        let spans = find_number_spans("有两个人", NumberConversion::Digits);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].replacement, "2");
    }

    #[test]
    fn digits_rejects_non_numbers() {
        for raw in [
            "",
            "点",
            "负",
            "三点",
            "点五",
            "一百点二点三",
            "hello",
            "123",
        ] {
            assert_eq!(parse_chinese_number(raw), None, "{raw}");
        }
    }

    #[test]
    fn arabic_formats_lower_without_leading_yi() {
        for (raw, expected) in [
            ("0", "零"),
            ("5", "五"),
            ("10", "十"),
            ("12", "十二"),
            ("20", "二十"),
            ("100", "一百"),
            ("101", "一百零一"),
            ("110", "一百一十"),
            ("1001", "一千零一"),
            ("10000", "一万"),
            ("10005", "一万零五"),
            ("100000", "十万"),
            ("123", "一百二十三"),
            ("12.5", "十二点五"),
            ("-5", "负五"),
        ] {
            assert_eq!(
                format_arabic_token(raw, false),
                Some(expected.to_owned()),
                "{raw}"
            );
        }
    }

    #[test]
    fn arabic_formats_upper_financial() {
        for (raw, expected) in [
            ("0", "零"),
            ("10", "拾"),
            ("12", "拾贰"),
            ("123", "壹佰贰拾叁"),
            ("10005", "壹万零伍"),
        ] {
            assert_eq!(
                format_arabic_token(raw, true),
                Some(expected.to_owned()),
                "{raw}"
            );
        }
    }

    #[test]
    fn lower_maps_upper_chars() {
        assert_eq!(map_run_to_upper("一百二十"), "壹佰贰拾");
        let spans = find_number_spans("共壹佰元", NumberConversion::ChineseLower);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].replacement, "一百");
    }

    #[test]
    fn spans_skip_clean_text() {
        assert_eq!(
            find_number_spans("你好世界", NumberConversion::Digits).len(),
            0
        );
        assert_eq!(find_number_spans("", NumberConversion::Digits).len(), 0);
        assert_eq!(find_number_spans("123", NumberConversion::Off).len(), 0);
        // 已是目标形式不再打痕迹
        assert_eq!(find_number_spans("123", NumberConversion::Digits).len(), 0);
        assert_eq!(
            find_number_spans("一百", NumberConversion::ChineseLower).len(),
            0
        );
    }

    #[test]
    fn range_hyphen_is_not_a_sign() {
        let spans = find_number_spans("3-5天", NumberConversion::ChineseLower);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].replacement, "三");
        assert_eq!(spans[1].replacement, "五");
    }

    #[test]
    fn apply_skips_lexicon_replacement_zone() {
        let segments = vec![
            TextSegment {
                kind: TextSegmentKind::Unchanged,
                text: "共".to_owned(),
            },
            TextSegment {
                kind: TextSegmentKind::Original,
                text: "一百".to_owned(),
            },
            TextSegment {
                kind: TextSegmentKind::Replacement,
                text: "一百".to_owned(),
            },
            TextSegment {
                kind: TextSegmentKind::Unchanged,
                text: "有一百二十三个人".to_owned(),
            },
        ];
        let (out, merged) =
            apply_number_detailed("共一百有一百二十三个人", segments, NumberConversion::Digits);
        assert_eq!(out, "共一百有123个人");
        // 替换区原样保留，只在未改动区新增删改痕迹
        assert_eq!(merged.len(), 7);
        assert_eq!(merged[3].kind, TextSegmentKind::Unchanged);
        assert_eq!(merged[3].text, "有");
        assert_eq!(merged[4].kind, TextSegmentKind::Original);
        assert_eq!(merged[4].text, "一百二十三");
        assert_eq!(merged[5].kind, TextSegmentKind::Replacement);
        assert_eq!(merged[5].text, "123");
        assert_eq!(merged[6].kind, TextSegmentKind::Unchanged);
    }

    #[test]
    fn apply_without_segments_builds_trace() {
        let (out, segments) = apply_number_detailed("有123个人", Vec::new(), NumberConversion::Off);
        assert_eq!(out, "有123个人");
        assert_eq!(segments.len(), 0);

        let (out, segments) =
            apply_number_detailed("有123个人", Vec::new(), NumberConversion::ChineseLower);
        assert_eq!(out, "有一百二十三个人");
        assert_eq!(segments.len(), 4);
        assert_eq!(segments[0].kind, TextSegmentKind::Unchanged);
        assert_eq!(segments[1].kind, TextSegmentKind::Original);
        assert_eq!(segments[1].text, "123");
        assert_eq!(segments[2].kind, TextSegmentKind::Replacement);
        assert_eq!(segments[2].text, "一百二十三");
        assert_eq!(segments[3].kind, TextSegmentKind::Unchanged);
    }
}

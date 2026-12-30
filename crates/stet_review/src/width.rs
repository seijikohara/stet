//! Finds full-width and half-width forms of the same characters.

use std::ops::Range;

use crate::{
    Finding, Replacement, Rule,
    script::{is_half_width_katakana, is_japanese, is_kanji},
    text::Text,
};

/// The distance from an ASCII character to its full-width form.
const FULL_WIDTH_OFFSET: u32 = 0xFEE0;

/// The half-width Katakana characters from U+FF66 to U+FF9D in normal width.
const KATAKANA: &str = "ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン";
/// The first character of [`KATAKANA`] in half width.
const FIRST_KATAKANA: u32 = 0xFF66;
const VOICED_MARK: char = '\u{FF9E}';
const SEMI_VOICED_MARK: char = '\u{FF9F}';

/// The index of a block and the place of a pair of parentheses in it.
type Pair = (usize, Range<usize>);

/// Reviews the width of the characters in the Japanese blocks.
pub(crate) fn review(texts: &[Text], findings: &mut Vec<Finding>) {
    let blocks = || {
        texts
            .iter()
            .enumerate()
            .filter(|(_, text)| is_japanese(&text.visible))
    };
    let has_half_width = blocks().any(|(_, text)| {
        text.visible
            .contains(|character: char| character.is_ascii_alphanumeric())
    });
    for (_, text) in blocks() {
        for range in runs(&text.visible, is_half_width_katakana) {
            let normal = normal_katakana(&text.visible[range.clone()]);
            findings.push(finding(
                text,
                &range,
                "Half-width Katakana is hard to read, and a search does not find it.",
                &normal,
            ));
        }
        if has_half_width {
            for range in runs(&text.visible, is_full_width_alphanumeric) {
                let original = &text.visible[range.clone()];
                let half = original.chars().map(half_width).collect::<String>();
                let reason = format!(
                    "“{original}” is full-width, but other letters and digits here are half-width."
                );
                findings.push(finding(text, &range, reason, &half));
            }
        }
    }
    review_parentheses(texts, blocks().map(|(block, _)| block), findings);
}

/// Finds the less frequent form of the parentheses around Japanese text.
fn review_parentheses(
    texts: &[Text],
    blocks: impl Iterator<Item = usize>,
    findings: &mut Vec<Finding>,
) {
    let (mut full, mut half): (Vec<Pair>, Vec<Pair>) = (Vec::new(), Vec::new());
    for block in blocks {
        let visible = &texts[block].visible;
        full.extend(pairs(visible, '（', '）').map(|range| (block, range)));
        half.extend(pairs(visible, '(', ')').map(|range| (block, range)));
    }
    if full.is_empty() || half.is_empty() {
        return;
    }
    let (others, form, (opening, closing)) = if half.len() > full.len() {
        (full, "full-width", ('(', ')'))
    } else {
        (half, "half-width", ('（', '）'))
    };
    for (block, range) in others {
        let text = &texts[block];
        let mut finding = text.finding(
            Rule::MixedWidth,
            &range,
            format!(
                "These parentheses are {form}, but most parentheses around Japanese text here \
                 are not."
            ),
            format!("Write “{opening}” and “{closing}”."),
        );
        // The content can include syntax and literals, so copy it from the source.
        let content = text
            .source(&finding.range)
            .trim_start_matches(['（', '('])
            .trim_end_matches(['）', ')']);
        finding.replacements.push(Replacement {
            range: finding.range.clone(),
            text: format!("{opening}{content}{closing}"),
        });
        findings.push(finding);
    }
}

fn finding(text: &Text, range: &Range<usize>, reason: impl Into<String>, new: &str) -> Finding {
    let mut finding = text.finding(Rule::MixedWidth, range, reason, format!("Write “{new}”."));
    finding.replacements = text.replacement(range, new).into_iter().collect();
    finding
}

/// Returns the pairs of parentheses with Japanese text and without other
/// parentheses in them.
fn pairs(text: &str, opening: char, closing: char) -> impl Iterator<Item = Range<usize>> {
    text.match_indices(opening).filter_map(move |(start, _)| {
        let content = &text[start + opening.len_utf8()..];
        let end = content.find(['（', '）', '(', ')', '\n'])?;
        (content[end..].starts_with(closing) && is_japanese_word(&content[..end]))
            .then(|| start..start + opening.len_utf8() + end + closing.len_utf8())
    })
}

/// Returns whether a part of a Japanese text contains Japanese characters.
fn is_japanese_word(text: &str) -> bool {
    is_japanese(text) || text.contains(is_kanji)
}

/// Returns the longest parts of a text with only matching characters.
fn runs(text: &str, matches: fn(char) -> bool) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for (start, character) in text
        .char_indices()
        .filter(|(_, character)| matches(*character))
    {
        let end = start + character.len_utf8();
        match runs.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => runs.push(start..end),
        }
    }
    runs
}

fn is_full_width_alphanumeric(character: char) -> bool {
    matches!(character, '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
}

fn half_width(character: char) -> char {
    char::from_u32(u32::from(character) - FULL_WIDTH_OFFSET).unwrap_or(character)
}

/// Returns half-width Katakana in normal width. A separate voiced mark becomes
/// part of the character before it.
fn normal_katakana(text: &str) -> String {
    let mut normal = String::new();
    for character in text.chars() {
        let distance = match character {
            VOICED_MARK => 1,
            SEMI_VOICED_MARK => 2,
            _ => {
                let index = (u32::from(character) - FIRST_KATAKANA) as usize;
                normal.extend(KATAKANA.chars().nth(index));
                continue;
            }
        };
        // The voiced characters follow their plain form, except "ヴ".
        let voiced = normal.pop().and_then(|plain| match plain {
            'ウ' => Some('ヴ'),
            _ => char::from_u32(u32::from(plain) + distance),
        });
        normal.extend(voiced);
    }
    normal
}

#[cfg(test)]
mod tests {
    use super::normal_katakana;
    use crate::{
        Rule,
        testing::{fixed, found},
    };

    #[test]
    fn finds_full_width_letters_next_to_half_width_ones() {
        assert_eq!(
            fixed(Rule::MixedWidth, "値は１２と 34 とＡＢである。"),
            "値は12と 34 とABである。"
        );
        assert_eq!(found(Rule::MixedWidth, "値は１２である。"), [""; 0]);
        assert_eq!(found(Rule::MixedWidth, "値は 12 である。"), [""; 0]);
    }

    #[test]
    fn converts_half_width_katakana() {
        assert_eq!(fixed(Rule::MixedWidth, "ｶﾞｲﾄﾞを読む。"), "ガイドを読む。");
        assert_eq!(normal_katakana("ｦｧｰｱﾝﾊﾟｳﾞ"), "ヲァーアンパヴ");
        assert_eq!(normal_katakana("ﾞ"), "");
    }

    #[test]
    fn finds_the_less_frequent_parentheses() {
        assert_eq!(
            fixed(
                Rule::MixedWidth,
                "値（必須）と型（任意）と名前(任意)を使う。"
            ),
            "値（必須）と型（任意）と名前（任意）を使う。"
        );
        // Parentheses around code and English are often half-width.
        assert_eq!(
            found(Rule::MixedWidth, "値（必須）と関数(foo、bar)を使う。"),
            [""; 0]
        );
        assert_eq!(
            found(Rule::MixedWidth, "値（必須と名前(任意)を使う。"),
            [""; 0]
        );
    }
}

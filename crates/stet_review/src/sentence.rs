//! Splits text into sentences.

use std::ops::Range;

use crate::script::closing_bracket;

/// Words whose full stop does not end a sentence.
const ABBREVIATIONS: &[&str] = &[
    "a.k.a", "al", "approx", "cf", "dr", "e.g", "eg", "eq", "fig", "i.e", "ie", "mr", "mrs", "ms",
    "resp", "st", "viz", "vs", "w.r.t",
];

/// Returns the positions of the sentences of an English text.
pub(crate) fn english(text: &str) -> Vec<Range<usize>> {
    let mut sentences = Vec::new();
    let mut start = 0;
    let mut resume = 0;
    for (position, character) in text.char_indices() {
        if position < resume {
            continue;
        }
        if character == '\n' {
            push(&mut sentences, text, start..position);
            start = position + 1;
        } else if matches!(character, '.' | '!' | '?') {
            let rest = &text[position..];
            let after = rest.trim_start_matches(['.', '!', '?', ')', ']', '"', '\'', '”', '’']);
            let end = text.len() - after.len();
            resume = end;
            if (after.is_empty() || after.starts_with(char::is_whitespace))
                && !continues(&text[start..position], after, rest.starts_with(".."))
            {
                push(&mut sentences, text, start..end);
                start = end;
            }
        }
    }
    push(&mut sentences, text, start..text.len());
    sentences
}

/// Returns whether a sentence continues after a full stop.
fn continues(before: &str, after: &str, is_ellipsis: bool) -> bool {
    let word = before
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or_default()
        .trim_start_matches(['(', '[', '"', '“', '\'']);
    let next_is_lowercase = after
        .trim_start()
        .starts_with(|next: char| next.is_lowercase());
    if is_ellipsis || word.eq_ignore_ascii_case("etc") {
        return next_is_lowercase;
    }
    let is_initial = word.len() == 1 && word.starts_with(|letter: char| letter.is_uppercase());
    let is_abbreviation = ABBREVIATIONS
        .iter()
        .any(|abbreviation| word.eq_ignore_ascii_case(abbreviation));
    !after.trim().is_empty() && (is_abbreviation || is_initial)
}

/// Returns the positions of the sentences of a Japanese text.
///
/// A full stop inside brackets belongs to the sentence around the brackets. If
/// the brackets start a sentence and contain a full stop, they are a sentence.
pub(crate) fn japanese(text: &str) -> Vec<Range<usize>> {
    let brackets = brackets(text);
    let mut sentences = Vec::new();
    let mut start = 0;
    let mut resume = 0;
    for (position, character) in text.char_indices() {
        if position < resume {
            continue;
        }
        let end = position + character.len_utf8();
        if character == '\n' {
            push(&mut sentences, text, start..position);
            start = end;
        } else if let Some(bracket) = brackets.iter().find(|range| range.start == position) {
            resume = bracket.end;
            let is_sentence = text[start..position].trim().is_empty()
                && matches!(character, '（' | '(')
                && ends_sentence(text[..bracket.end].trim_end_matches(['）', ')']));
            if is_sentence {
                push(&mut sentences, text, start..bracket.end);
                start = bracket.end;
            }
        } else if is_terminator(character, &text[..position], &text[end..]) {
            let rest =
                text[end..].trim_start_matches(['。', '！', '？', '!', '?', '」', '』', '）']);
            resume = text.len() - rest.len();
            push(&mut sentences, text, start..resume);
            start = resume;
        }
    }
    push(&mut sentences, text, start..text.len());
    sentences
}

/// Returns whether a character ends a Japanese sentence.
fn is_terminator(character: char, before: &str, after: &str) -> bool {
    match character {
        '。' | '．' | '！' | '？' => true,
        // These characters also occur in names, numbers, and code.
        '.' | '!' | '?' => {
            (after.is_empty() || after.starts_with(char::is_whitespace))
                && before.ends_with(|previous: char| !previous.is_ascii())
        }
        _ => false,
    }
}

/// Returns whether the text ends with a complete Japanese sentence.
pub(crate) fn ends_sentence(text: &str) -> bool {
    text.ends_with(['。', '．', '！', '？'])
}

/// Returns the positions of the outermost pairs of brackets. An opening bracket
/// without its partner is not a bracket.
pub(crate) fn brackets(text: &str) -> Vec<Range<usize>> {
    let mut pairs = Vec::new();
    let mut resume = 0;
    for (position, character) in text.char_indices() {
        if position < resume {
            continue;
        }
        let Some(closing) = closing_bracket(character) else {
            continue;
        };
        if let Some(end) = end_of_bracket(&text[position..], character, closing) {
            resume = position + end;
            pairs.push(position..resume);
        }
    }
    pairs
}

/// Returns the end of the bracket at the start of the text.
fn end_of_bracket(text: &str, opening: char, closing: char) -> Option<usize> {
    let mut depth = 0;
    for (position, character) in text.char_indices() {
        if character == opening {
            depth += 1;
        } else if character == closing {
            depth -= 1;
            if depth == 0 {
                return Some(position + character.len_utf8());
            }
        } else if character == '\n' {
            return None;
        }
    }
    None
}

/// Adds a sentence without the spaces around it.
fn push(sentences: &mut Vec<Range<usize>>, text: &str, range: Range<usize>) {
    let sentence = &text[range.clone()];
    let start = range.start + sentence.len() - sentence.trim_start().len();
    let end = start + sentence.trim().len();
    if start < end {
        sentences.push(start..end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(split: fn(&str) -> Vec<Range<usize>>, text: &str) -> Vec<&str> {
        split(text).into_iter().map(|range| &text[range]).collect()
    }

    #[test]
    fn english_sentences_end_at_a_full_stop_before_a_space() {
        assert_eq!(
            split(
                english,
                "Open Cargo.toml. Set 1.5! (Why?) It \"works.\" serde is fast"
            ),
            [
                "Open Cargo.toml.",
                "Set 1.5!",
                "(Why?)",
                "It \"works.\"",
                "serde is fast"
            ]
        );
    }

    #[test]
    fn abbreviations_do_not_end_an_english_sentence() {
        for text in [
            "Use a tool, e.g. Cargo, to build it.",
            "Use a tool (i.e. Cargo).",
            "Files, sockets, etc. are open.",
            "Ask J. Smith.",
            "Wait... then stop.",
        ] {
            assert_eq!(split(english, text), [text]);
        }
        assert_eq!(
            split(english, "Open files, sockets, etc. Close them."),
            ["Open files, sockets, etc.", "Close them."]
        );
        assert_eq!(split(english, "One vs."), ["One vs."]);
    }

    #[test]
    fn a_hard_line_break_ends_a_sentence() {
        assert_eq!(split(english, "One\nTwo"), ["One", "Two"]);
        assert_eq!(split(japanese, "一つ目\n二つ目"), ["一つ目", "二つ目"]);
    }

    #[test]
    fn japanese_sentences_end_at_a_full_stop_outside_brackets() {
        assert_eq!(
            split(japanese, "設定する。本当？ version 1.5 を使う．次へ。"),
            ["設定する。", "本当？", "version 1.5 を使う．", "次へ。"]
        );
        for text in [
            "設定（既定値を使う。変更もできる。）を保存する。",
            "「保存しますか。」と表示する。",
            "foo! を呼ぶ。",
        ] {
            assert_eq!(split(japanese, text), [text]);
        }
    }

    #[test]
    fn brackets_with_a_full_stop_can_be_a_sentence() {
        assert_eq!(
            split(japanese, "保存する。（変更もできる。）次へ進む。"),
            ["保存する。", "（変更もできる。）", "次へ進む。"]
        );
        assert_eq!(
            split(japanese, "（任意）名前を入力する。"),
            ["（任意）名前を入力する。"]
        );
    }

    #[test]
    fn a_bracket_without_its_partner_hides_no_full_stop() {
        assert_eq!(
            split(japanese, "1）開く。（閉じる。次へ。"),
            ["1）開く。", "（閉じる。", "次へ。"]
        );
    }
}

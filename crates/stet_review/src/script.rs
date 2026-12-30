//! The writing systems of characters.

pub(crate) fn is_hiragana(character: char) -> bool {
    matches!(character, '\u{3041}'..='\u{309F}')
}

/// Returns whether the character is part of a Katakana word. The middle dot
/// separates words, so it is not included.
pub(crate) fn is_katakana(character: char) -> bool {
    matches!(character, '\u{30A1}'..='\u{30FA}' | '\u{30FC}'..='\u{30FF}')
}

pub(crate) fn is_half_width_katakana(character: char) -> bool {
    matches!(character, '\u{FF66}'..='\u{FF9F}')
}

pub(crate) fn is_kanji(character: char) -> bool {
    matches!(character, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '々')
}

/// Returns whether the text is Japanese. Kanji alone can also be Chinese.
pub(crate) fn is_japanese(text: &str) -> bool {
    text.chars()
        .any(|character| is_hiragana(character) || is_katakana(character))
}

/// Returns whether Japanese text puts no space next to the character.
pub(crate) fn is_wide(character: char) -> bool {
    is_hiragana(character)
        || is_katakana(character)
        || is_kanji(character)
        || matches!(character, '\u{3000}'..='\u{303F}' | '・' | '\u{FF01}'..='\u{FF60}')
}

/// Returns the pairs of brackets in which a full stop does not end the sentence
/// around them.
pub(crate) fn closing_bracket(character: char) -> Option<char> {
    match character {
        '（' => Some('）'),
        '(' => Some(')'),
        '「' => Some('」'),
        '『' => Some('』'),
        '【' => Some('】'),
        '［' => Some('］'),
        '[' => Some(']'),
        '“' => Some('”'),
        _ => None,
    }
}

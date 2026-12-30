//! The scripts of Japanese text, which has no spaces between words.

/// A script that shows where a word starts or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Script {
    /// Kanji.
    Han,
    Hiragana,
    Katakana,
    /// Letters, digits, and `_` of a language with spaces between words.
    Spaced,
}

/// Returns the script of a character in a word. White space, punctuation, and
/// symbols have no script.
pub(crate) fn script(character: char) -> Option<Script> {
    match character {
        '\u{3041}'..='\u{309F}' => Some(Script::Hiragana),
        // The middle dot separates words.
        '\u{30A1}'..='\u{30FA}'
        | '\u{30FC}'..='\u{30FF}'
        | '\u{31F0}'..='\u{31FF}'
        | '\u{FF66}'..='\u{FF9F}' => Some(Script::Katakana),
        '々' | '〆' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' => Some(Script::Han),
        '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}' => Some(Script::Han),
        '_' => Some(Script::Spaced),
        _ if character.is_alphanumeric() => Some(Script::Spaced),
        _ => None,
    }
}

/// Returns whether the character is kana or kanji.
pub(crate) fn is_japanese(character: char) -> bool {
    script(character).is_some_and(|script| script != Script::Spaced)
}

/// Returns whether a word can end between two characters. In Japanese text, a word
/// can end where the script changes.
pub(crate) fn is_word_boundary(before: Option<char>, after: Option<char>) -> bool {
    let script = |character: Option<char>| character.and_then(script);
    script(before).is_none() || script(before) != script(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_boundaries_of_words() {
        let is_boundary = |before: char, after: char| is_word_boundary(Some(before), Some(after));
        for (before, after) in [
            ('a', ' '),
            ('の', '検'),
            ('t', 'の'),
            ('・', 'ア'),
            ('+', '+'),
        ] {
            assert!(is_boundary(before, after), "{before}{after}");
        }
        for (before, after) in [
            ('a', '1'),
            ('a', '_'),
            ('検', '査'),
            ('タ', 'ー'),
            ('人', '々'),
        ] {
            assert!(!is_boundary(before, after), "{before}{after}");
        }
        assert!(is_word_boundary(None, Some('a')) && is_word_boundary(Some('a'), None));
    }
}

//! Splits an English sentence into words.

use std::ops::Range;

use crate::text::{LITERAL, Text};

/// A word of an English sentence, or something that counts as a word, such as a
/// number, a path, or inline code.
#[derive(Debug)]
pub(crate) struct Word<'a> {
    /// The position in the visible text.
    pub range: Range<usize>,
    /// The word in lower case. It is empty if the word is not only letters,
    /// hyphens, and apostrophes.
    pub lower: &'a str,
    /// Whether only spaces separate the word from the word before it.
    pub follows: bool,
}

/// Returns the words of a sentence.
pub(crate) fn words<'a>(text: &'a Text, sentence: &Range<usize>) -> Vec<Word<'a>> {
    let mut words: Vec<Word> = Vec::new();
    let mut position = sentence.start;
    for chunk in text.visible[sentence.clone()].split(is_separator) {
        let start = position + chunk.len() - chunk.trim_start_matches(is_punctuation).len();
        let end = position + chunk.trim_end_matches(is_punctuation).len();
        position += chunk.len();
        position += text.visible[position..]
            .chars()
            .next()
            .map_or(0, char::len_utf8);
        if start >= end || !text.visible[start..end].contains(is_content) {
            continue;
        }
        let follows = words.last().is_some_and(|previous| {
            text.visible[previous.range.end..start]
                .chars()
                .all(char::is_whitespace)
        });
        let lower = &text.lower[start..end];
        let is_word = lower
            .chars()
            .all(|character| character.is_alphabetic() || matches!(character, '-' | '\'' | '’'));
        words.push(Word {
            range: start..end,
            lower: if is_word { lower } else { "" },
            follows,
        });
    }
    words
}

/// Returns whether the words from `index` on are the words of the phrase, with
/// only spaces between them.
pub(crate) fn has_phrase(words: &[Word], index: usize, phrase: &str) -> bool {
    let mut rest = words[index..].iter();
    phrase.split(' ').enumerate().all(|(position, expected)| {
        rest.next()
            .is_some_and(|word| word.lower == expected && (position == 0 || word.follows))
    })
}

/// Returns the position of the words from `index` on.
pub(crate) fn phrase_range(words: &[Word], index: usize, count: usize) -> Range<usize> {
    words[index].range.start..words[index + count - 1].range.end
}

/// Returns `text` with the case of the first letter of `original`.
pub(crate) fn with_case_of(original: &str, text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) if original.starts_with(char::is_uppercase) => {
            first.to_uppercase().chain(characters).collect()
        }
        _ => text.to_owned(),
    }
}

fn is_separator(character: char) -> bool {
    character.is_whitespace() || matches!(character, '—' | '…')
}

fn is_punctuation(character: char) -> bool {
    matches!(
        character,
        ',' | '.'
            | ';'
            | ':'
            | '!'
            | '?'
            | '('
            | ')'
            | '['
            | ']'
            | '"'
            | '\''
            | '“'
            | '”'
            | '‘'
            | '’'
            | '*'
    )
}

fn is_content(character: char) -> bool {
    character.is_alphanumeric() || character == LITERAL
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Prose, ProseKind};

    fn lower_words(sentence: &str) -> Vec<String> {
        let prose = Prose::new(ProseKind::Paragraph, 0, sentence);
        let text = Text::new(&prose);
        let words = words(&text, &(0..text.visible.len()));
        words.iter().map(|word| word.lower.to_owned()).collect()
    }

    #[test]
    fn names_and_paths_are_not_words() {
        assert_eq!(
            lower_words("It’s \"Well-known\" (see /etc, foo_bar, v1.0) — a - b"),
            ["it’s", "well-known", "see", "", "", "", "a", "b"]
        );
    }

    #[test]
    fn punctuation_ends_a_phrase() {
        let prose = Prose::new(ProseKind::Paragraph, 0, "In order to. In order, to");
        let text = Text::new(&prose);
        let words = words(&text, &(0..text.visible.len()));
        assert!(has_phrase(&words, 0, "in order to"));
        assert!(!has_phrase(&words, 3, "in order to"));
        assert!(!has_phrase(&words, 5, "to in"));
        assert_eq!(phrase_range(&words, 0, 3), 0..11);
    }

    #[test]
    fn a_replacement_starts_with_the_same_case() {
        assert_eq!(with_case_of("In order to", "to"), "To");
        assert_eq!(with_case_of("in order to", "to"), "to");
        assert_eq!(with_case_of("Utilize", ""), "");
    }
}

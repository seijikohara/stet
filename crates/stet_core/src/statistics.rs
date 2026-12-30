//! The length of a text, and the time to read it.

use std::{ops::Range, time::Duration};

use unicode_segmentation::UnicodeSegmentation as _;

use crate::{
    markdown::{Markdown, Style},
    script::{Script, is_japanese, script},
    visible,
};

/// The English words that an adult reads in one minute without a sound. The value is
/// the mean of 190 studies (Brysbaert, 2019).
const WORDS_PER_MINUTE: f64 = 238.0;

/// The Japanese characters that an adult reads in one minute. The usual estimates are
/// between 400 and 600.
const JAPANESE_CHARACTERS_PER_MINUTE: f64 = 500.0;

const SECONDS_PER_MINUTE: f64 = 60.0;

/// The length of the text that a reader sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    /// The words of the languages with spaces between words, such as English.
    pub words: usize,
    /// The characters of all languages without white space. Punctuation counts.
    pub characters: usize,
    /// The kana and the kanji.
    pub japanese_characters: usize,
}

impl Statistics {
    /// Counts the text in a range of the document, such as the selection.
    ///
    /// The numbers do not include marks, HTML tags, front matter, and code blocks. A
    /// long document needs some milliseconds, so call the function in the background.
    pub fn of(markdown: &Markdown, range: &Range<usize>) -> Self {
        let mut result = Self::default();
        for (block, part) in visible::selected(markdown, range) {
            for text_range in block.text_ranges() {
                if let Some(range) = visible::intersection(&text_range, &part) {
                    let pieces = visible::pieces(block, range);
                    result.add(&visible::text_without(&pieces, |style| {
                        *style == Style::Html
                    }));
                }
            }
        }
        result
    }

    fn add(&mut self, text: &str) {
        if text.is_ascii() {
            let is_visible = |byte: &u8| !byte.is_ascii_whitespace();
            self.characters += text.bytes().filter(is_visible).count();
        } else {
            for grapheme in text.graphemes(true) {
                let is_visible = !grapheme.chars().all(char::is_whitespace);
                self.characters += usize::from(is_visible);
                self.japanese_characters += usize::from(grapheme.starts_with(is_japanese));
            }
        }
        // A word without spaces around it ends at Japanese text, as in "Rustの本".
        for part in text.split(|character: char| {
            character.is_whitespace() || is_japanese(character) || is_separator(character)
        }) {
            let has_letters = part
                .chars()
                .any(|character| character != '_' && script(character) == Some(Script::Spaced));
            self.words += usize::from(has_letters);
        }
    }

    /// Returns the time to read the text.
    ///
    /// The time is `words / 238 + japanese_characters / 500` minutes. Each character
    /// belongs to only one of the two terms, so the sum is also right for a text with
    /// both languages.
    pub fn reading_time(&self) -> Duration {
        let minutes = self.words as f64 / WORDS_PER_MINUTE
            + self.japanese_characters as f64 / JAPANESE_CHARACTERS_PER_MINUTE;
        Duration::from_secs_f64(minutes * SECONDS_PER_MINUTE)
    }
}

/// Returns whether the character is a dash between two words, or the punctuation of
/// Japanese text.
fn is_separator(character: char) -> bool {
    matches!(character, '—' | '\u{3000}'..='\u{303F}' | '・' | '\u{FF00}'..='\u{FF65}')
        && !character.is_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(text: &str) -> (usize, usize, usize) {
        let statistics = Statistics::of(&Markdown::parse(text), &(0..text.len()));
        (
            statistics.words,
            statistics.characters,
            statistics.japanese_characters,
        )
    }

    #[test]
    fn counts_words_and_characters() {
        for (text, expected) in [
            ("", (0, 0, 0)),
            ("One two-part word, isn't it?", (5, 24, 0)),
            ("a - b — c—d 3.5", (5, 10, 0)),
            ("日本語の文章です。", (0, 9, 8)),
            ("Rustの本、GUIを 使う", (2, 13, 5)),
            ("カ\u{3099}イト\u{3099}・👨‍👩‍👧", (0, 5, 3)),
        ] {
            assert_eq!(count(text), expected, "{text}");
        }
    }

    #[test]
    fn counts_only_the_text_that_the_reader_sees() {
        assert_eq!(
            count("## **un**able [text](https://a.example/b)\n"),
            (2, 10, 0)
        );
        assert_eq!(count("---\ntitle: a\n---\n```\ncode\n```\n"), (0, 0, 0));
        assert_eq!(count("a <b>c</b> <!-- d -->"), (2, 2, 0));
        assert_eq!(count("| a b | c |\n|---|---|\n| d | e |\n"), (5, 5, 0));
        assert_eq!(count("- [ ] one\n- two\n"), (2, 6, 0));
    }

    #[test]
    fn counts_a_selection() {
        let text = "one two\n\nthree **four** five\n";
        let markdown = Markdown::parse(text);
        // The selection is "two", "three", and "fo".
        let statistics = Statistics::of(&markdown, &(4..19));
        assert_eq!((statistics.words, statistics.characters), (3, 10));
        assert_eq!(Statistics::of(&markdown, &(3..3)), Statistics::default());
    }

    #[test]
    fn adds_the_times_of_both_languages() {
        let time = |words, japanese_characters| {
            let statistics = Statistics {
                words,
                japanese_characters,
                ..Statistics::default()
            };
            statistics.reading_time().as_secs()
        };
        assert_eq!((time(0, 0), time(238, 0), time(0, 500)), (0, 60, 60));
        assert_eq!(time(476, 250), 150);
    }
}

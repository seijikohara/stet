//! Connects the review with a spelling checker.
//!
//! The crate has no dictionary. The caller passes [`SpellingText::text`] to the checker of
//! the operating system, and [`SpellingText::finding`] explains each unknown word.

use std::ops::Range;

use crate::{
    Finding, Prose, Replacement, Rule, Term,
    script::{is_japanese, is_wide},
    sentence,
    text::Text,
    word::words,
};

/// A language that starts every noun with a capital letter.
const CAPITALIZED_NOUNS: &str = "de";

/// The visible text of a block without its syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellingText {
    /// The text for the checker. The character U+FFFC is in the place of code and of
    /// addresses.
    pub text: String,
    words: Vec<Word>,
}

/// A word that can have a wrong spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Word {
    /// The position in the visible text.
    range: Range<usize>,
    /// The position of the first byte in the document.
    start: usize,
    /// Whether the word is capitalized inside a sentence, as a name is.
    is_capitalized: bool,
}

/// A word that the spelling checker does not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownWord {
    /// The position in [`SpellingText::text`], in bytes.
    pub range: Range<usize>,
    /// The code of the language, such as `en` or `de`.
    pub language: String,
}

impl SpellingText {
    /// Returns the text of a block, or `None` for a block without a word to check.
    ///
    /// Japanese has no spaces between its words, so the function leaves out blocks with
    /// kana.
    pub fn new(prose: &Prose<'_>) -> Option<Self> {
        let text = Text::new(prose);
        if is_japanese(&text.visible) {
            return None;
        }
        let words: Vec<_> = sentence::english(&text.visible)
            .iter()
            .flat_map(|sentence| words(&text, sentence).into_iter().enumerate())
            .filter(|(_, word)| !word.lower.is_empty())
            .filter_map(|(index, word)| {
                let source = text.source_range(&word.range);
                let mut letters = text.visible[word.range.clone()].chars();
                let is_capitalized = letters.next().is_some_and(char::is_uppercase) && index > 0;
                let is_name = letters.any(|letter| letter.is_uppercase() || is_wide(letter));
                let is_whole = source.len() == word.range.len();
                (is_whole && !is_name).then_some(Word {
                    range: word.range,
                    start: source.start,
                    is_capitalized,
                })
            })
            .collect();
        (!words.is_empty()).then_some(Self {
            text: text.visible,
            words,
        })
    }

    /// Returns whether an unknown word can be a mistake. Names, code, and the words of the
    /// glossary are not mistakes.
    pub fn is_mistake(&self, word: &UnknownWord, glossary: &[Term]) -> bool {
        self.word_with(&word.range).is_some_and(|found| {
            let unknown = &self.text[word.range.clone()];
            let mut own_words = glossary
                .iter()
                .flat_map(|term| [&term.avoid, &term.prefer])
                .flat_map(|text| text.split_whitespace());
            (!found.is_capitalized || word.language.starts_with(CAPITALIZED_NOUNS))
                && !own_words.any(|own| own.to_lowercase() == unknown.to_lowercase())
        })
    }

    /// Explains an unknown word. [`Finding::suggest`] adds the guesses of the checker.
    pub fn finding(&self, word: &UnknownWord) -> Option<Finding> {
        let found = self.word_with(&word.range)?;
        let start = found.start + word.range.start - found.range.start;
        let range = start..start + word.range.len();
        Some(Finding {
            rule: Rule::Spelling,
            severity: Rule::Spelling.severity(),
            reason: format!(
                "The dictionary of macOS does not contain “{}”.",
                &self.text[word.range.clone()]
            ),
            advice: "Correct the word, or keep it.".to_owned(),
            replacements: Vec::new(),
            range,
        })
    }

    /// Returns the word that contains a range. The checker can report a part of a word with
    /// a hyphen.
    fn word_with(&self, range: &Range<usize>) -> Option<&Word> {
        let index = self
            .words
            .partition_point(|word| word.range.end < range.end);
        let word = self.words.get(index)?;
        let is_inside = word.range.start <= range.start && !range.is_empty();
        (is_inside && self.text.get(range.clone()).is_some()).then_some(word)
    }
}

impl Finding {
    /// Suggests the words that the writer can mean with an unknown word. The first guess
    /// fits best.
    pub fn suggest(&mut self, guesses: &[String]) {
        match guesses {
            [] => return,
            [guess] => self.advice = format!("Write “{guess}”, or keep the word."),
            _ => "Select the correct word, or keep your text.".clone_into(&mut self.advice),
        }
        let replacements = guesses.iter().map(|guess| Replacement {
            range: self.range.clone(),
            text: guess.clone(),
        });
        self.replacements = replacements.collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProseKind, Span, SpanKind};

    const START: usize = 50;

    fn unknown(text: &SpellingText, word: &str) -> UnknownWord {
        let start = text.text.find(word).unwrap();
        UnknownWord {
            range: start..start + word.len(),
            language: "en".into(),
        }
    }

    /// Returns whether the review reports a word that the checker does not know.
    fn is_mistake(text: &str, word: &str) -> bool {
        let prose = Prose::new(ProseKind::Paragraph, START, text);
        SpellingText::new(&prose).is_some_and(|text| text.is_mistake(&unknown(&text, word), &[]))
    }

    #[test]
    fn a_finding_replaces_only_the_word() {
        let source = "A **mispeled** word\n> and a well-knwon `teh` one.";
        let span = |part: &str, kind| {
            let start = START + source.find(part).unwrap();
            Span {
                range: start..start + part.len(),
                kind,
            }
        };
        let mut prose = Prose::new(ProseKind::Paragraph, START, source);
        prose.spans = vec![
            span("**", SpanKind::Syntax),
            span("** word", SpanKind::Syntax),
            span("> ", SpanKind::Syntax),
            span("`teh`", SpanKind::Literal),
        ];
        prose.spans[1].range.end = prose.spans[1].range.start + 2;
        let text = SpellingText::new(&prose).unwrap();
        assert_eq!(text.text, "A mispeled word and a well-knwon \u{FFFC} one.");
        for word in ["mispeled", "knwon"] {
            let mut finding = text.finding(&unknown(&text, word)).unwrap();
            let advice = finding.advice.clone();
            finding.suggest(&[]);
            assert_eq!(
                (finding.advice.clone(), finding.replacements.len()),
                (advice, 0)
            );
            finding.suggest(&["one".into(), "two".into()]);
            let range = finding.range.clone();
            assert_eq!(&source[range.start - START..range.end - START], word);
            assert_eq!(finding.replacements.len(), 2);
            assert!(finding.replacements.iter().all(|new| new.range == range));
        }
    }

    #[test]
    fn names_and_code_are_not_mistakes() {
        assert!(is_mistake("Teh file.", "Teh"));
        assert!(is_mistake("One. “Teh file.”", "Teh"));
        assert!(is_mistake("the (teh) file", "teh"));
        for (text, word) in [
            ("Install Homebrew first.", "Homebrew"),
            ("The mysqld2 server.", "mysqld"),
            ("The file foo_bar.txt.", "foo_bar"),
            ("Run macOSX.", "macOSX"),
            ("The APIS.", "APIS"),
            ("Open /usr/libexec now.", "libexec"),
            ("設定 teh を保存する。", "teh"),
            ("Mail kohra@example.com.", "kohra"),
        ] {
            assert!(!is_mistake(text, word), "{text}");
        }
    }

    #[test]
    fn german_nouns_are_not_names() {
        let prose = Prose::new(ProseKind::Paragraph, 0, "Das ist ein Fehlerr.");
        let text = SpellingText::new(&prose).unwrap();
        let mut word = unknown(&text, "Fehlerr");
        assert!(!text.is_mistake(&word, &[]));
        word.language = "de".into();
        assert!(text.is_mistake(&word, &[]));
    }

    #[test]
    fn the_words_of_the_glossary_are_not_mistakes() {
        let prose = Prose::new(ProseKind::Paragraph, 0, "Tidewatter and the runnner.");
        let text = SpellingText::new(&prose).unwrap();
        let glossary = [Term {
            avoid: "job runnner".into(),
            prefer: "tidewatter".into(),
        }];
        for word in ["Tidewatter", "runnner"] {
            assert!(text.is_mistake(&unknown(&text, word), &[]));
            assert!(!text.is_mistake(&unknown(&text, word), &glossary));
        }
    }

    #[test]
    fn a_wrong_range_has_no_finding() {
        let prose = Prose::new(ProseKind::Paragraph, 0, "One é two");
        let text = SpellingText::new(&prose).unwrap();
        for range in [0..0, 0..9, 5..6, 20..30, 3..4] {
            let word = UnknownWord {
                range: range.clone(),
                language: String::new(),
            };
            assert_eq!(text.finding(&word), None, "{range:?}");
        }
    }
}

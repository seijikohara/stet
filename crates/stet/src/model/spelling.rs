//! The unknown words of a document.

use std::collections::{HashMap, HashSet};

use stet_macos::Misspelling;
use stet_review::{Finding, SpellingText, Term, UnknownWord};

/// The length of a request to macOS in bytes. macOS needs about 0.2 seconds for the text, so
/// the first marks of a long document appear early.
const REQUEST_LENGTH: usize = 32 * 1024;
/// The number of suggestions for a word. The later ones differ more from the word.
const GUESS_LIMIT: usize = 5;
/// macOS finds the language of each paragraph on its own.
const SEPARATOR: &str = "\n\n";

/// The answers of macOS. A change of one paragraph needs a check of only this paragraph.
#[derive(Debug, Default)]
pub struct Spelling {
    /// The unknown words of each paragraph, without guesses.
    paragraphs: HashMap<String, Vec<Misspelling>>,
    /// The guesses for a word in a language. Only a word with an open card needs them.
    guesses: HashMap<(String, String), Vec<String>>,
}

/// The paragraphs that macOS did not check yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub text: String,
    paragraphs: Vec<String>,
}

impl Spelling {
    /// Forgets the paragraphs that the document does not contain any more.
    pub fn retain(&mut self, texts: &[SpellingText]) {
        let current: HashSet<&str> = texts.iter().map(|text| text.text.as_str()).collect();
        self.paragraphs
            .retain(|text, _| current.contains(text.as_str()));
    }

    /// Returns the next paragraphs to check, or `None` when macOS checked all of them.
    pub fn next_request(&self, texts: &[SpellingText]) -> Option<Request> {
        let mut request = Request {
            text: String::new(),
            paragraphs: Vec::new(),
        };
        let mut seen = HashSet::new();
        for SpellingText { text, .. } in texts {
            if self.paragraphs.contains_key(text) || !seen.insert(text) {
                continue;
            }
            let length = request.text.len() + text.len();
            if length > REQUEST_LENGTH && !request.paragraphs.is_empty() {
                break;
            }
            request.text.push_str(text);
            request.text.push_str(SEPARATOR);
            request.paragraphs.push(text.clone());
        }
        (!request.paragraphs.is_empty()).then_some(request)
    }

    /// Records the answer to a request. The words are in the order of the text.
    pub fn record(&mut self, request: Request, found: Vec<Misspelling>) {
        let mut found = found.into_iter().peekable();
        let mut start = 0;
        for text in request.paragraphs {
            let end = start + text.len();
            let mut words = Vec::new();
            while let Some(mut word) = found.next_if(|word| word.range.start < end) {
                word.range = word.range.start - start..word.range.end.min(end) - start;
                words.push(word);
            }
            self.paragraphs.insert(text, words);
            start = end + SEPARATOR.len();
        }
    }

    /// Returns the guesses for a word in a language, and asks `guess` for a new word.
    pub fn guesses(
        &mut self,
        word: &str,
        language: &str,
        guess: fn(&str, &str) -> Vec<String>,
    ) -> &[String] {
        let key = (word.to_owned(), language.to_owned());
        self.guesses.entry(key).or_insert_with(|| {
            let mut guesses = guess(word, language);
            guesses.truncate(GUESS_LIMIT);
            guesses
        })
    }

    /// Returns the findings for the paragraphs that macOS checked, with the languages of the
    /// words. A finding has the known guesses.
    pub fn findings(&self, texts: &[SpellingText], glossary: &[Term]) -> Vec<(Finding, String)> {
        let words = texts.iter().flat_map(|text| {
            let words = self.paragraphs.get(&text.text).into_iter().flatten();
            words.map(move |word| (text, word))
        });
        words
            .filter_map(|(text, word)| {
                let word = UnknownWord {
                    range: word.range.clone(),
                    language: word.language.clone(),
                };
                if !text.is_mistake(&word, glossary) {
                    return None;
                }
                let mut finding = text.finding(&word)?;
                let key = (text.text[word.range].to_owned(), word.language);
                if let Some(guesses) = self.guesses.get(&key) {
                    finding.suggest(guesses);
                }
                Some((finding, key.1))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use stet_review::{Prose, ProseKind};

    use super::*;

    fn texts(paragraphs: &[&str]) -> Vec<SpellingText> {
        let mut start = 0;
        let texts = paragraphs.iter().filter_map(|text| {
            let prose = Prose::new(ProseKind::Paragraph, start, text);
            start += text.len() + SEPARATOR.len();
            SpellingText::new(&prose)
        });
        texts.collect()
    }

    /// Finds the word `teh` in the way of macOS.
    fn found(text: &str) -> Vec<Misspelling> {
        text.match_indices("teh")
            .map(|(start, word)| Misspelling {
                range: start..start + word.len(),
                language: "en".into(),
            })
            .collect()
    }

    #[test]
    fn a_change_needs_a_check_of_only_its_paragraph() {
        let mut spelling = Spelling::default();
        let old = texts(&[
            "One teh file.",
            "Two files.",
            "Read teh text, teh long one.",
        ]);
        let request = spelling.next_request(&old).unwrap();
        let answer = found(&request.text);
        spelling.record(request, answer);
        assert_eq!(spelling.next_request(&old), None);
        let ranges = |findings: Vec<(Finding, String)>| -> Vec<_> {
            let findings = findings.into_iter();
            findings.map(|(finding, _)| finding.range).collect()
        };
        assert_eq!(ranges(spelling.findings(&old, &[])), [4..7, 32..35, 42..45]);

        let new = texts(&["One teh file.", "Two.", "Read teh text, teh long one."]);
        spelling.retain(&new);
        let request = spelling.next_request(&new).unwrap();
        assert_eq!(request.text, "Two.\n\n");
        spelling.record(request, Vec::new());
        assert_eq!(ranges(spelling.findings(&new, &[])), [4..7, 26..29, 36..39]);
    }

    #[test]
    fn a_long_document_needs_several_requests() {
        let long = "word ".repeat(REQUEST_LENGTH / 5);
        let paragraphs = [long.as_str(), "short", &long[5..], "short"];
        let texts = texts(&paragraphs);
        let mut spelling = Spelling::default();
        let mut count = 0;
        while let Some(request) = spelling.next_request(&texts) {
            spelling.record(request, Vec::new());
            count += 1;
        }
        assert_eq!(count, 2);
    }

    #[test]
    fn a_word_needs_its_guesses_once() {
        let mut spelling = Spelling::default();
        let texts = texts(&["One teh file.", "Read teh text."]);
        let request = spelling.next_request(&texts).unwrap();
        let answer = found(&request.text);
        spelling.record(request, answer);
        let known = |spelling: &Spelling| {
            let findings = spelling.findings(&texts, &[]).into_iter();
            findings
                .map(|(finding, language)| (finding.replacements.len(), language))
                .collect::<Vec<_>>()
        };
        assert_eq!(known(&spelling), [(0, "en".into()), (0, "en".into())]);
        let guess = |_: &str, _: &str| vec!["the".to_owned(); GUESS_LIMIT + 1];
        assert_eq!(spelling.guesses("teh", "en", guess).len(), GUESS_LIMIT);
        let again = |_: &str, _: &str| panic!("the guesses are known");
        assert_eq!(spelling.guesses("teh", "en", again).len(), GUESS_LIMIT);
        let expected = (GUESS_LIMIT, "en".into());
        assert_eq!(known(&spelling), [expected.clone(), expected]);
    }
}

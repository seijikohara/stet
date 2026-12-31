//! The spelling checker of macOS.
//!
//! The functions read the dictionaries, and they never add a word. macOS selects the
//! language of each sentence, unless the user selected one language in the system settings.

use std::{cell::Cell, ops::Range, ptr::NonNull};

use block2::RcBlock;
use objc2_app_kit::NSSpellChecker;
use objc2_foundation::{
    NSArray, NSInteger, NSOrthography, NSRange, NSString, NSTextCheckingResult, NSTextCheckingType,
};

/// The app has no list of ignored words, so all documents share one tag.
const DOCUMENT_TAG: NSInteger = 0;
/// The code of macOS for text without a recognized language.
const UNDETERMINED: &str = "und";

/// A word that no dictionary contains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misspelling {
    /// The position in the checked text, in bytes.
    pub range: Range<usize>,
    /// The code of the language, such as `en`. It is empty when macOS does not know the
    /// language.
    pub language: String,
}

/// Searches for unknown words in the background, and passes them to `finish` on another
/// thread.
///
/// Call the function on the main thread.
pub fn check_spelling(text: &str, finish: impl FnOnce(Vec<Misspelling>) + Send + 'static) {
    let string = NSString::from_str(text);
    let range = NSRange::new(0, string.length());
    let types = NSTextCheckingType::Spelling | NSTextCheckingType::Orthography;
    let text = text.to_owned();
    let finish = Cell::new(Some(finish));
    let completed = RcBlock::new(
        move |_: NSInteger,
              results: NonNull<NSArray<NSTextCheckingResult>>,
              _: NonNull<NSOrthography>,
              _: NSInteger| {
            // SAFETY: The array is valid during the call of the handler.
            let results = unsafe { results.as_ref() };
            if let Some(finish) = finish.take() {
                finish(misspellings(&text, results));
            }
        },
    );
    // SAFETY: The range contains the whole string, and there are no options. The block owns
    // its values, which are `Send`, and macOS calls it once.
    unsafe {
        NSSpellChecker::sharedSpellChecker()
            .requestCheckingOfString_range_types_options_inSpellDocumentWithTag_completionHandler(
                &string,
                range,
                types.0,
                None,
                DOCUMENT_TAG,
                Some(&completed),
            );
    }
}

/// Returns the words that a writer can mean with an unknown word. The first one fits best.
///
/// The function waits some milliseconds for another process. Call it on the main thread.
pub fn guess_words(word: &str, language: &str) -> Vec<String> {
    let string = NSString::from_str(word);
    let language = (!language.is_empty()).then(|| NSString::from_str(language));
    let guesses = NSSpellChecker::sharedSpellChecker()
        .guessesForWordRange_inString_language_inSpellDocumentWithTag(
            NSRange::new(0, string.length()),
            &string,
            language.as_deref(),
            DOCUMENT_TAG,
        );
    guesses.map_or_else(Vec::new, |guesses| {
        guesses.iter().map(|guess| guess.to_string()).collect()
    })
}

/// Reads the results, which are in the order of the text. A sentence comes before its words.
fn misspellings(text: &str, results: &NSArray<NSTextCheckingResult>) -> Vec<Misspelling> {
    let mut language = String::new();
    let mut position = Position::new(text);
    let mut found = Vec::new();
    for result in results {
        let kind = result.resultType();
        if kind == NSTextCheckingType::Orthography {
            language = result
                .orthography()
                .map(|orthography| orthography.dominantLanguage().to_string())
                .filter(|language| language != UNDETERMINED)
                .unwrap_or_default();
        } else if kind == NSTextCheckingType::Spelling {
            let range = result.range();
            let start = position.byte(range.location);
            found.push(Misspelling {
                range: start..position.byte(range.end()),
                language: language.clone(),
            });
        }
    }
    found
}

/// Converts increasing positions in UTF-16 units to positions in bytes.
struct Position<'a> {
    rest: std::str::Chars<'a>,
    units: usize,
    bytes: usize,
}

impl<'a> Position<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            rest: text.chars(),
            units: 0,
            bytes: 0,
        }
    }

    fn byte(&mut self, units: usize) -> usize {
        while self.units < units
            && let Some(character) = self.rest.next()
        {
            self.units += character.len_utf16();
            self.bytes += character.len_utf8();
        }
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    #[test]
    fn finds_the_unknown_words_of_each_language() {
        let text = "🙂 The file has a mispeled word.\n\nDieser Satz enthält einen Fehlerr.\n";
        let (sender, receiver) = mpsc::channel();
        check_spelling(text, move |found| sender.send(found).unwrap());
        let found = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        let words: Vec<_> = found
            .iter()
            .map(|word| (&text[word.range.clone()], &word.language[..2]))
            .collect();
        assert_eq!(words, [("mispeled", "en"), ("Fehlerr", "de")]);
    }

    #[test]
    fn guesses_the_correct_word() {
        for language in ["en", "en_JP", ""] {
            let guesses = guess_words("recieve", language);
            assert!(
                guesses.contains(&"receive".to_owned()),
                "{language} {guesses:?}"
            );
        }
        assert_eq!(guess_words("", "en"), [""; 0]);
    }
}

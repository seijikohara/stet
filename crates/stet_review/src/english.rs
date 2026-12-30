//! The rules that read one English sentence.

use std::ops::Range;

use crate::{
    Finding, ProseKind, Replacement, Rule, passive, sentence,
    text::Text,
    word::{Word, has_phrase, phrase_range, with_case_of, words},
};

/// The number of words of the longest sentence without a finding. The style
/// guides of the UK government and of Microsoft recommend the limit.
const MAX_WORDS: usize = 25;

/// Words that almost every long English sentence contains. A sentence without
/// them is in another language, or it is a list of names.
const COMMON_WORDS: &[&str] = &["the", "and", "of", "to", "with", "for", "that"];

/// Verbs after "just" in instructions. "Just" before another word usually means
/// "only" or "recently".
const VERBS_AFTER_JUST: &[&str] = &[
    "add", "build", "call", "change", "click", "copy", "create", "do", "download", "drop",
    "enable", "import", "include", "install", "make", "need", "open", "pass", "paste", "press",
    "put", "replace", "run", "select", "set", "type", "use", "work", "works", "write",
];

/// Vague words with the advice for each word.
const VAGUE_WORDS: &[(&str, &str)] = &[
    ("simply", REMOVE),
    ("easily", NAME_THE_STEPS),
    ("effortlessly", NAME_THE_STEPS),
    ("obviously", REMOVE),
    ("basically", REMOVE),
    ("etc", COMPLETE_THE_LIST),
    ("and so on", COMPLETE_THE_LIST),
    ("and so forth", COMPLETE_THE_LIST),
];
const REMOVE: &str = "Remove the word.";
const NAME_THE_STEPS: &str = "Remove the word, or name the steps or the result that you mean.";
const COMPLETE_THE_LIST: &str =
    "List every item, or start the list with “such as” and end it with a real item.";

/// Phrases with a shorter form. An empty form removes the phrase.
const WORDY_PHRASES: &[(&str, &str)] = &[
    ("in order to", "to"),
    ("so as to", "to"),
    ("due to the fact that", "because"),
    ("owing to the fact that", "because"),
    ("in spite of the fact that", "although"),
    ("despite the fact that", "although"),
    ("in the event that", "if"),
    ("until such time as", "until"),
    ("at this point in time", "now"),
    ("at the present time", "now"),
    ("at all times", "always"),
    ("in the near future", "soon"),
    ("on a regular basis", "regularly"),
    ("on a daily basis", "daily"),
    ("with the exception of", "except"),
    ("for the purpose of", "for"),
    ("for the purposes of", "for"),
    ("with regard to", "about"),
    ("with regards to", "about"),
    ("in close proximity to", "near"),
    ("in conjunction with", "with"),
    ("a large number of", "many"),
    ("the majority of", "most"),
    ("each and every", "every"),
    ("first and foremost", "first"),
    ("take into consideration", "consider"),
    ("has the ability to", "can"),
    ("have the ability to", "can"),
    ("is able to", "can"),
    ("are able to", "can"),
    ("make use of", "use"),
    ("makes use of", "uses"),
    ("making use of", "using"),
    ("prior to", "before"),
    ("subsequent to", "after"),
    ("utilize", "use"),
    ("utilizes", "uses"),
    ("utilized", "used"),
    ("utilizing", "using"),
    ("it should be noted that", ""),
    ("it is important to note that", ""),
    ("please note that", ""),
];

/// Negative words with the positive word for "not" and the negative word.
const NEGATIVE_WORDS: &[(&str, &str)] = &[
    ("impossible", "possible"),
    ("insignificant", "significant"),
    ("uncommon", "common"),
    ("unimportant", "important"),
    ("unlike", "like"),
    ("unlikely", "likely"),
    ("unnecessary", "necessary"),
    ("unreasonable", "reasonable"),
    ("unusual", "usual"),
    ("without", "with"),
];

/// Verbs after "please" that ask the reader for a favor. "Please" is polite
/// there.
const FAVORS: &[&str] = &[
    "ask",
    "check",
    "cite",
    "consider",
    "contact",
    "contribute",
    "donate",
    "email",
    "feel",
    "file",
    "help",
    "join",
    "let",
    "report",
    "send",
    "share",
    "star",
    "submit",
    "support",
    "tell",
];
/// Words soon after "please" that also show a request for a favor, as in
/// "please open an issue".
const CONTRIBUTIONS: &[&str] = &[
    "bug",
    "discussion",
    "feedback",
    "hesitate",
    "issue",
    "issues",
    "pr",
    "pull",
    "report",
    "request",
    "ticket",
];

/// Nouns with the verb of two words that they come from.
const NOUNS_OF_VERBS: &[(&str, &str)] = &[
    ("backup", "back up"),
    ("checkout", "check out"),
    ("cleanup", "clean up"),
    ("fallback", "fall back"),
    ("login", "log in"),
    ("logon", "log on"),
    ("logout", "log out"),
    ("lookup", "look up"),
    ("rollback", "roll back"),
    ("setup", "set up"),
    ("shutdown", "shut down"),
    ("signup", "sign up"),
];
/// Words with a verb after them.
const WORDS_BEFORE_VERBS: &[&str] = &[
    "can", "cannot", "could", "may", "might", "must", "shall", "should", "will", "would", "can't",
    "don't", "won't", "you", "we", "they",
];
/// Words before a "to" that has a noun after it.
const WORDS_BEFORE_NOUNS: &[&str] = &[
    "access",
    "according",
    "addition",
    "alternative",
    "back",
    "belongs",
    "changes",
    "close",
    "compared",
    "due",
    "equivalent",
    "go",
    "goes",
    "limited",
    "link",
    "links",
    "moved",
    "navigate",
    "next",
    "prior",
    "redirect",
    "redirects",
    "refer",
    "related",
    "relative",
    "return",
    "returns",
    "similar",
    "specific",
    "switch",
    "switches",
    "up",
];
/// Words after a verb of [`NOUNS_OF_VERBS`]. Another word can be a second noun,
/// as in "to login pages".
const WORDS_AFTER_VERBS: &[&str] = &[
    "a", "all", "an", "and", "any", "as", "at", "before", "each", "every", "first", "for", "from",
    "in", "it", "its", "multiple", "my", "on", "or", "our", "the", "their", "them", "this", "to",
    "using", "via", "when", "with", "without", "your",
];

/// Reviews the sentences of an English block.
pub(crate) fn review(text: &Text, findings: &mut Vec<Finding>) {
    for sentence in sentence::english(&text.visible) {
        let words = words(text, &sentence);
        if matches!(text.prose.kind, ProseKind::Paragraph | ProseKind::ListItem) {
            findings.extend(long_sentence(text, &sentence, &words));
            findings.extend(passive::find(text, &words));
        }
        for index in 0..words.len() {
            if is_quoted(text, &words[index].range) {
                continue;
            }
            findings.extend(vague_word(text, &words, index));
            findings.extend(wordy_phrase(text, &words, index));
            findings.extend(double_negative(text, &words, index));
            findings.extend(please(text, &words, index));
            findings.extend(noun_as_verb(text, &words, index));
        }
    }
}

fn long_sentence(text: &Text, sentence: &Range<usize>, words: &[Word]) -> Option<Finding> {
    let is_english = words.iter().any(|word| COMMON_WORDS.contains(&word.lower));
    (words.len() > MAX_WORDS && is_english).then(|| {
        text.finding(
            Rule::LongSentence,
            sentence,
            format!(
                "This sentence has {} words. Sentences over {MAX_WORDS} words are hard to follow.",
                words.len()
            ),
            "Split it into sentences with one idea each, or turn the items into a list.",
        )
    })
}

fn vague_word(text: &Text, words: &[Word], index: usize) -> Option<Finding> {
    let next = words.get(index + 1).filter(|next| next.follows);
    if words[index].lower == "just" {
        let is_instruction = next.is_some_and(|next| VERBS_AFTER_JUST.contains(&next.lower));
        let is_only = index > 0 && matches!(words[index - 1].lower, "not" | "than" | "was" | "is");
        return (is_instruction && !is_only).then(|| {
            let mut finding = text.finding(
                Rule::VagueWord,
                &words[index].range,
                "“Just” tells the reader that a step is easy. The step can be hard for the reader.",
                REMOVE,
            );
            finding.replacements = removal(text, words, index, 1).into_iter().collect();
            finding
        });
    }
    let (phrase, advice) = VAGUE_WORDS
        .iter()
        .find(|(phrase, _)| has_phrase(words, index, phrase))?;
    // "More simply" and "most easily" compare two ways.
    if index > 0 && matches!(words[index - 1].lower, "more" | "most") {
        return None;
    }
    let count = phrase.split(' ').count();
    let mut range = phrase_range(words, index, count);
    let reason = match *advice {
        COMPLETE_THE_LIST => {
            if *phrase == "etc" && text.visible[range.end..].starts_with('.') {
                range.end += 1;
            }
            format!(
                "“{}” hides the other items from the reader.",
                &text.visible[range.clone()]
            )
        }
        _ => format!(
            "“{}” judges the difficulty and adds no fact.",
            &text.visible[range.clone()]
        ),
    };
    let mut finding = text.finding(Rule::VagueWord, &range, reason, *advice);
    if *advice == REMOVE {
        finding.replacements = removal(text, words, index, count).into_iter().collect();
    }
    Some(finding)
}

fn wordy_phrase(text: &Text, words: &[Word], index: usize) -> Option<Finding> {
    let (phrase, short) = WORDY_PHRASES
        .iter()
        .find(|(phrase, _)| has_phrase(words, index, phrase))?;
    let count = phrase.split(' ').count();
    let range = phrase_range(words, index, count);
    let original = &text.visible[range.clone()];
    let (advice, replacement) = if short.is_empty() {
        (
            "Remove the phrase and start with the fact.".to_owned(),
            removal(text, words, index, count),
        )
    } else {
        let short = with_case_of(original, short);
        (format!("Write “{short}”."), text.replacement(&range, short))
    };
    let reason = if count == 1 {
        format!("“{original}” has a shorter word with the same meaning.")
    } else {
        format!("“{original}” uses {count} words for a short idea.")
    };
    let mut finding = text.finding(Rule::WordyPhrase, &range, reason, advice);
    finding.replacements = replacement.into_iter().collect();
    Some(finding)
}

fn double_negative(text: &Text, words: &[Word], index: usize) -> Option<Finding> {
    let next = words.get(index + 1).filter(|next| next.follows)?;
    let (_, positive) = NEGATIVE_WORDS
        .iter()
        .find(|(negative, _)| *negative == next.lower)?;
    let word = &words[index];
    let positive = match word.lower {
        "not" => (*positive).to_owned(),
        // The verb stays, so "isn't uncommon" becomes "is common".
        "isn't" | "isn’t" | "aren't" | "aren’t" | "wasn't" | "wasn’t" => {
            let original = &text.visible[word.range.clone()];
            let verb = original.trim_end_matches(['n', 't', '\'', '’']);
            format!("{verb} {positive}")
        }
        _ => return None,
    };
    let range = phrase_range(words, index, 2);
    let mut finding = text.finding(
        Rule::DoubleNegative,
        &range,
        format!(
            "“{}” contains two negations that cancel each other.",
            &text.visible[range.clone()]
        ),
        format!("Write “{positive}”, or state how often or how much."),
    );
    finding.replacements = text.replacement(&range, positive).into_iter().collect();
    Some(finding)
}

fn please(text: &Text, words: &[Word], index: usize) -> Option<Finding> {
    if words[index].lower != "please" || has_phrase(words, index, "please note that") {
        return None;
    }
    let rest = &words[index + 1..];
    let next = rest.first().filter(|next| next.follows)?;
    let asks_for_favor = FAVORS.contains(&next.lower)
        || rest
            .iter()
            .take(4)
            .any(|word| CONTRIBUTIONS.contains(&word.lower));
    // In "to please" and "could you please", the word is not part of an
    // instruction.
    let is_instruction =
        index == 0 || !matches!(words[index - 1].lower, "to" | "you" | "will" | "would");
    (is_instruction && !asks_for_favor && !next.lower.is_empty()).then(|| {
        let mut finding = text.finding(
            Rule::Please,
            &words[index].range,
            "“Please” makes an instruction sound optional.",
            "Remove the word and start with the verb.",
        );
        finding.replacements = removal(text, words, index, 1).into_iter().collect();
        finding
    })
}

fn noun_as_verb(text: &Text, words: &[Word], index: usize) -> Option<Finding> {
    let word = &words[index];
    let (noun, verb) = NOUNS_OF_VERBS
        .iter()
        .find(|(noun, _)| *noun == word.lower)?;
    let previous = words[..index].last().filter(|_| word.follows)?;
    let is_verb = if previous.lower == "to" {
        index < 2 || !WORDS_BEFORE_NOUNS.contains(&words[index - 2].lower)
    } else {
        WORDS_BEFORE_VERBS.contains(&previous.lower)
    };
    let has_object = match words.get(index + 1) {
        Some(next) if next.follows => WORDS_AFTER_VERBS.contains(&next.lower),
        _ => true,
    };
    (is_verb && has_object).then(|| {
        let mut finding = text.finding(
            Rule::NounAsVerb,
            &word.range,
            format!("“{noun}” is a noun, but this sentence needs a verb."),
            format!("Write “{verb}”."),
        );
        finding.replacements = text.replacement(&word.range, *verb).into_iter().collect();
        finding
    })
}

/// Creates a replacement that removes words and the space or the comma after
/// them. If the words start with a capital letter, the next word gets it.
fn removal(text: &Text, words: &[Word], index: usize, count: usize) -> Option<Replacement> {
    let start = words[index].range.start;
    let next = words.get(index + count)?;
    let end = words[index + count - 1].range.end;
    if !matches!(&text.visible[end..next.range.start], " " | ", ") {
        return None;
    }
    if text.visible[start..].starts_with(char::is_uppercase) {
        let next_word = &text.visible[next.range.clone()];
        let capitalized = with_case_of("A", next_word);
        text.replacement(&(start..next.range.end), capitalized)
    } else {
        text.replacement(&(start..next.range.start), "")
    }
}

/// Returns whether quotation marks surround the word. The text is then about the
/// word.
fn is_quoted(text: &Text, range: &Range<usize>) -> bool {
    text.visible[..range.start].ends_with(['"', '“', '\'', '‘'])
        && text.visible[range.end..]
            .trim_start_matches(['.', ','])
            .starts_with(['"', '”', '\'', '’'])
}

#[cfg(test)]
mod tests {
    use crate::{
        ProseKind, Rule,
        testing::{fixed, found, found_in},
    };

    /// Returns a sentence with a number of words.
    fn sentence(count: usize) -> String {
        format!("The{}.", " word".repeat(count - 1))
    }

    #[test]
    fn a_long_sentence_has_more_than_25_words() {
        assert_eq!(found(Rule::LongSentence, &sentence(25)), [""; 0]);
        assert_eq!(found(Rule::LongSentence, &sentence(26)), [sentence(26)]);
        // Two sentences are not one long sentence.
        let text = format!("{} {}", sentence(20), sentence(20));
        assert_eq!(found(Rule::LongSentence, &text), [""; 0]);
    }

    #[test]
    fn only_paragraphs_and_lists_have_long_sentences() {
        let text = sentence(26);
        for (kind, count) in [
            (ProseKind::Paragraph, 1),
            (ProseKind::ListItem, 1),
            (ProseKind::Heading { level: 1 }, 0),
            (ProseKind::TableCell, 0),
        ] {
            assert_eq!(found_in(kind, Rule::LongSentence, &text).len(), count);
        }
    }

    #[test]
    fn a_long_text_in_another_language_is_not_a_long_sentence() {
        let text = "Der Parser liest die Datei ".repeat(6);
        assert_eq!(found(Rule::LongSentence, &text), [""; 0]);
    }

    #[test]
    fn finds_vague_words() {
        for (text, word) in [
            ("You can simply run it.", "simply"),
            ("It easily handles files.", "easily"),
            ("Open files, sockets, etc.", "etc."),
            ("It reads files (text, images, etc.) quickly.", "etc."),
            ("It reads files, sockets, and so on.", "and so on"),
            ("Just add the crate.", "Just"),
        ] {
            assert_eq!(found(Rule::VagueWord, text), [word], "{text}");
        }
    }

    #[test]
    fn ignores_words_with_another_meaning() {
        for text in [
            "It is just a wrapper.",
            "It reads not just text but also images.",
            "The service just started.",
            "The word \"simply\" is vague.",
            "Or more simply, run it.",
            "Edit the file in /etc now.",
            "This is a just-in-time compiler.",
        ] {
            assert_eq!(found(Rule::VagueWord, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_fix_removes_a_vague_word_with_its_space() {
        for (text, new) in [
            ("You can simply run it.", "You can run it."),
            ("Simply run it.", "Run it."),
            ("Basically, a file is a list.", "A file is a list."),
        ] {
            assert_eq!(fixed(Rule::VagueWord, text), new);
        }
        // The writer has to complete the list.
        let text = "Open files, etc.";
        assert_eq!(fixed(Rule::VagueWord, text), text);
    }

    #[test]
    fn shortens_wordy_phrases() {
        for (text, new) in [
            ("In order to run it, wait.", "To run it, wait."),
            (
                "Stop it prior to\nthe update.",
                "Stop it before\nthe update.",
            ),
            ("We utilize the cache.", "We use the cache."),
            ("Please note that the file moves.", "The file moves."),
        ] {
            assert_eq!(fixed(Rule::WordyPhrase, text), new);
        }
        for text in ["Sort them in order, to find it.", "They are in order."] {
            assert_eq!(found(Rule::WordyPhrase, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn replaces_double_negatives() {
        for (text, new) in [
            ("It is not uncommon.", "It is common."),
            ("It isn't unusual.", "It is usual."),
            ("It is not without risk.", "It is with risk."),
        ] {
            assert_eq!(fixed(Rule::DoubleNegative, text), new);
        }
        for text in [
            "It is not common.",
            "It is uncommon.",
            "Is it? If not, without it.",
        ] {
            assert_eq!(found(Rule::DoubleNegative, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn removes_please_from_instructions() {
        for (text, new) in [
            ("Please run the tests.", "Run the tests."),
            ("To build it, please run Cargo.", "To build it, run Cargo."),
        ] {
            assert_eq!(fixed(Rule::Please, text), new);
        }
        for text in [
            "Please open an issue.",
            "Please report bugs.",
            "Please do not hesitate to ask.",
            "It is hard to please everyone.",
            "Could you please run it?",
            "Yes, please.",
        ] {
            assert_eq!(found(Rule::Please, text), [""; 0], "{text}");
        }
        // Another rule finds the whole phrase.
        assert_eq!(found(Rule::Please, "Please note that it moves."), [""; 0]);
    }

    #[test]
    fn a_verb_needs_two_words() {
        for (text, new) in [
            (
                "You need to login to the server.",
                "You need to log in to the server.",
            ),
            (
                "Then you can setup the tool.",
                "Then you can set up the tool.",
            ),
            ("It will fallback.", "It will fall back."),
        ] {
            assert_eq!(fixed(Rule::NounAsVerb, text), new);
        }
        for text in [
            "The login is slow.",
            "Go to login.",
            "It redirects to login pages.",
            "You can log in.",
            "This is similar to setup in Python.",
        ] {
            assert_eq!(found(Rule::NounAsVerb, text), [""; 0], "{text}");
        }
    }
}

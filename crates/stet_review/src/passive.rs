//! Finds English verbs in the passive voice.

use crate::{
    Finding, Rule,
    text::Text,
    word::{Word, phrase_range},
};

/// The forms of "be".
const BE: &[&str] = &[
    "am",
    "are",
    "aren't",
    "aren’t",
    "be",
    "been",
    "being",
    "is",
    "isn't",
    "isn’t",
    "was",
    "wasn't",
    "wasn’t",
    "were",
    "weren't",
    "weren’t",
];

/// Adverbs between "be" and a verb that do not end in "ly".
const ADVERBS: &[&str] = &[
    "also", "always", "either", "first", "often", "never", "not", "now", "once", "only", "still",
    "then", "thus",
];

/// Past participles of irregular verbs. The list has no participles that are
/// usually adjectives, such as "known" and "broken".
const IRREGULAR_PARTICIPLES: &[&str] = &[
    "begun",
    "bent",
    "bought",
    "brought",
    "built",
    "cast",
    "caught",
    "chosen",
    "cut",
    "dealt",
    "drawn",
    "driven",
    "fed",
    "felt",
    "forgotten",
    "found",
    "frozen",
    "given",
    "heard",
    "held",
    "hit",
    "kept",
    "laid",
    "led",
    "made",
    "met",
    "overridden",
    "overwritten",
    "paid",
    "put",
    "read",
    "rebuilt",
    "redone",
    "reset",
    "rewritten",
    "rerun",
    "run",
    "said",
    "seen",
    "sent",
    "shot",
    "shown",
    "sold",
    "spent",
    "split",
    "stolen",
    "struck",
    "sought",
    "swept",
    "taken",
    "taught",
    "thought",
    "thrown",
    "told",
    "understood",
    "undone",
    "withdrawn",
    "woken",
];

/// Words that end in "ed" but are not verbs in the passive voice after "be".
const ADJECTIVES: &[&str] = &[
    "advanced",
    "affiliated",
    "aforementioned",
    "aimed",
    "animated",
    "ashamed",
    "based",
    "bed",
    "bored",
    "committed",
    "complicated",
    "concerned",
    "confused",
    "convinced",
    "dated",
    "dedicated",
    "delighted",
    "deprecated",
    "designed",
    "desired",
    "detailed",
    "distributed",
    "embed",
    "excited",
    "experienced",
    "feed",
    "focused",
    "geared",
    "hundred",
    "inclined",
    "indeed",
    "intended",
    "interested",
    "involved",
    "licensed",
    "limited",
    "located",
    "malformed",
    "mixed",
    "need",
    "needed",
    "nested",
    "opinionated",
    "opposed",
    "outdated",
    "pleased",
    "preferred",
    "red",
    "related",
    "relaxed",
    "required",
    "rooted",
    "satisfied",
    "seed",
    "shared",
    "shed",
    "sized",
    "sophisticated",
    "speed",
    "supposed",
    "surprised",
    "tired",
    "typed",
    "underpowered",
    "varied",
    "worried",
];

/// Verbs that start with "un". Other words with "un" and "ed" are adjectives,
/// such as "unused" and "unsupported".
const VERBS_WITH_UN: &[&str] = &[
    "unified",
    "uninstalled",
    "united",
    "unloaded",
    "unlocked",
    "unmounted",
    "unpacked",
    "unregistered",
    "unrolled",
    "unwrapped",
];

/// Participles that describe a state after "is" and "are", but an action after
/// "be", "been", and "being".
const STATES: &[&str] = &[
    "allowed",
    "bound",
    "closed",
    "completed",
    "connected",
    "disabled",
    "disconnected",
    "done",
    "enabled",
    "finished",
    "fixed",
    "guaranteed",
    "hidden",
    "installed",
    "left",
    "locked",
    "lost",
    "set",
    "sorted",
    "written",
];

/// Finds the passive verbs of a sentence.
pub(crate) fn find(text: &Text, words: &[Word]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if !BE.contains(&word.lower) {
            continue;
        }
        let after = words[index + 1..].iter().take_while(|next| next.follows);
        let adverbs = after.take_while(|next| is_adverb(next.lower)).count();
        let position = index + 1 + adverbs;
        let Some(verb) = words.get(position).filter(|verb| verb.follows) else {
            continue;
        };
        if !is_passive(word.lower, verb.lower) {
            continue;
        }
        let range = phrase_range(words, index, adverbs + 2);
        let phrase = &text.visible[range.clone()];
        let has_agent = words
            .get(position + 1)
            .is_some_and(|next| next.follows && next.lower == "by");
        findings.push(if has_agent {
            text.finding(
                Rule::PassiveVoice,
                &range,
                format!("“{phrase}” is passive, so the reader learns only later who acts."),
                "Start with the words after “by”, and use the active form of the verb.",
            )
        } else {
            text.finding(
                Rule::PassiveVoice,
                &range,
                format!("“{phrase}” is passive, and the verb does not tell who acts."),
                "Name the person or the program that acts, and use the active form of the verb.",
            )
        });
    }
    findings
}

fn is_adverb(word: &str) -> bool {
    ADVERBS.contains(&word) || (word.len() > 3 && word.ends_with("ly"))
}

fn is_passive(be: &str, verb: &str) -> bool {
    if STATES.contains(&verb) {
        return matches!(be, "be" | "been" | "being");
    }
    if IRREGULAR_PARTICIPLES.contains(&verb) {
        return true;
    }
    // A participle with a hyphen is an adjective, as in "well-tested".
    verb.ends_with("ed")
        && !verb.contains('-')
        && !ADJECTIVES.contains(&verb)
        && (!verb.starts_with("un") || VERBS_WITH_UN.contains(&verb))
}

#[cfg(test)]
mod tests {
    use crate::{Rule, testing::found};

    fn passive(text: &str) -> Vec<String> {
        found(Rule::PassiveVoice, text)
    }

    #[test]
    fn finds_regular_and_irregular_verbs() {
        assert_eq!(passive("The file is parsed."), ["is parsed"]);
        assert_eq!(passive("The files were not read."), ["were not read"]);
        assert_eq!(
            passive("It can be automatically rebuilt."),
            ["be automatically rebuilt"]
        );
        assert_eq!(passive("The tree is being changed."), ["being changed"]);
        assert_eq!(passive("The name isn’t used."), ["isn’t used"]);
    }

    #[test]
    fn ignores_adjectives_and_other_words() {
        for text in [
            "I am interested in it, and it is related to Rust.",
            "The value is undefined, and the crate is unmaintained.",
            "The code is well-tested.",
            "A key is required.",
            "It is indeed fast.",
            "All you have is speed.",
            "The parser is a shared, tested part.",
            "The parser reads the file that the user selected.",
            // The verb belongs to another clause.
            "This is, needless to say, tested.",
        ] {
            assert_eq!(passive(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_state_is_not_an_action() {
        assert_eq!(passive("The feature is enabled by default."), [""; 0]);
        assert_eq!(
            passive("The feature can be enabled in the settings."),
            ["be enabled"]
        );
    }

    #[test]
    fn the_advice_uses_the_agent_of_the_sentence() {
        let findings = crate::testing::review_text("The file is read by the parser.");
        assert!(findings[0].advice.contains("after “by”"));
        let findings = crate::testing::review_text("The file is read.");
        assert!(
            findings[0]
                .advice
                .contains("Name the person or the program")
        );
    }
}

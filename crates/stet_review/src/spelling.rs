//! Finds words with several spellings in one document.

use std::{collections::BTreeMap, ops::Range};

use crate::{
    Finding, Rule,
    script::{is_japanese, is_katakana},
    sentence,
    text::Text,
    word::{has_phrase, phrase_range, with_case_of, words},
};

/// The spellings of the same English word, in lower case.
const ENGLISH_SPELLINGS: &[&[&str]] = &[
    &["analyze", "analyse"],
    &["backend", "back end", "back-end"],
    &["behavior", "behaviour"],
    &["canceled", "cancelled"],
    &["codebase", "code base"],
    &["color", "colour"],
    &["customize", "customise"],
    &["dataset", "data set"],
    &["email", "e-mail"],
    &["favorite", "favourite"],
    &["filename", "file name"],
    &["frontend", "front end", "front-end"],
    &["hostname", "host name"],
    &["initialize", "initialise"],
    &["initialized", "initialised"],
    &["lifecycle", "life cycle"],
    &["metadata", "meta data", "meta-data"],
    &["multithreaded", "multi-threaded"],
    &["namespace", "name space"],
    &["optimize", "optimise"],
    &["optimized", "optimised"],
    &["organize", "organise"],
    &["plugin", "plug-in"],
    &["predefined", "pre-defined"],
    &["reusable", "re-usable"],
    &["reuse", "re-use"],
    &["serialize", "serialise"],
    &["serialized", "serialised"],
    &["subcommand", "sub-command"],
    &["subdirectory", "sub-directory"],
    &["timestamp", "time stamp"],
    &["username", "user name"],
    &["website", "web site"],
    &["whitespace", "white space"],
];

/// The spellings of the same Japanese word.
const JAPANESE_SPELLINGS: &[&[&str]] = &[
    &["ください", "下さい"],
    &["すべて", "全て"],
    &["インターフェース", "インターフェイス", "インタフェース"],
    &["ウィンドウ", "ウインドウ"],
    &["ソフトウェア", "ソフトウエア"],
    &["ハードウェア", "ハードウエア"],
];

/// The number of characters of the shortest Katakana word that the review
/// compares. In shorter words, the mark often changes the meaning, as in "ビル"
/// and "ビール".
const MIN_KATAKANA_LENGTH: usize = 3;

/// The places of the spellings of one word.
#[derive(Debug, Default)]
struct Spellings {
    occurrences: Vec<Occurrence>,
}

#[derive(Debug)]
struct Occurrence {
    /// The index of the block.
    block: usize,
    range: Range<usize>,
    /// The spelling without the mark of the plural.
    spelling: String,
    /// The text after the spelling in the same word, such as the "s" of a
    /// plural.
    ending: &'static str,
}

impl Spellings {
    /// Returns the most frequent spelling. If several spellings are equally
    /// frequent, the first one in the document wins.
    fn main(&self) -> Option<&str> {
        let count = |spelling: &str| {
            self.occurrences
                .iter()
                .filter(|other| other.spelling == spelling)
                .count()
        };
        let mut best: Option<(&str, usize)> = None;
        let mut known: Vec<&str> = Vec::new();
        for occurrence in &self.occurrences {
            let spelling = occurrence.spelling.as_str();
            if known.contains(&spelling) {
                continue;
            }
            known.push(spelling);
            let count = count(spelling);
            if best.is_none_or(|(_, highest)| count > highest) {
                best = Some((spelling, count));
            }
        }
        best.filter(|_| known.len() > 1).map(|(main, _)| main)
    }

    /// Creates a finding for each spelling that differs from the main one.
    fn findings(&self, rule: Rule, texts: &[Text]) -> Vec<Finding> {
        let Some(main) = self.main() else {
            return Vec::new();
        };
        let others = self
            .occurrences
            .iter()
            .filter(|occurrence| occurrence.spelling != main);
        others
            .map(|occurrence| {
                let text = &texts[occurrence.block];
                let original = &text.visible[occurrence.range.clone()];
                let mut finding = text.finding(
                    rule,
                    &occurrence.range,
                    format!("This document writes this word as “{main}” and as “{original}”."),
                    format!("Write “{main}” everywhere."),
                );
                let replacement = with_case_of(original, main) + occurrence.ending;
                finding.replacements = text
                    .replacement(&occurrence.range, replacement)
                    .into_iter()
                    .collect();
                finding
            })
            .collect()
    }
}

/// Reviews the spelling of the words in all blocks.
pub(crate) fn review(texts: &[Text], findings: &mut Vec<Finding>) {
    let mut english: BTreeMap<usize, Spellings> = BTreeMap::new();
    let mut japanese: BTreeMap<usize, Spellings> = BTreeMap::new();
    let mut katakana: BTreeMap<String, Spellings> = BTreeMap::new();
    for (block, text) in texts.iter().enumerate() {
        if is_japanese(&text.visible) {
            collect_japanese(block, text, &mut japanese);
            collect_katakana(block, text, &mut katakana);
        } else {
            collect_english(block, text, &mut english);
        }
    }
    for spellings in english.values().chain(japanese.values()) {
        findings.extend(spellings.findings(Rule::InconsistentTerm, texts));
    }
    for spellings in katakana.values() {
        findings.extend(spellings.findings(Rule::LongVowelMark, texts));
    }
}

fn collect_english(block: usize, text: &Text, groups: &mut BTreeMap<usize, Spellings>) {
    for sentence in sentence::english(&text.visible) {
        let words = words(text, &sentence);
        for index in 0..words.len() {
            for (group, spellings) in ENGLISH_SPELLINGS.iter().enumerate() {
                let found = spellings.iter().find_map(|spelling| {
                    if has_phrase(&words, index, spelling) {
                        return Some((spelling, ""));
                    }
                    let is_plural = words[index].lower.starts_with(&spelling[..1])
                        && has_phrase(&words, index, &format!("{spelling}s"));
                    is_plural.then_some((spelling, "s"))
                });
                if let Some((spelling, ending)) = found {
                    let count = spelling.split(' ').count();
                    groups
                        .entry(group)
                        .or_default()
                        .occurrences
                        .push(Occurrence {
                            block,
                            range: phrase_range(&words, index, count),
                            spelling: (*spelling).to_owned(),
                            ending,
                        });
                }
            }
        }
    }
}

fn collect_japanese(block: usize, text: &Text, groups: &mut BTreeMap<usize, Spellings>) {
    for (group, spellings) in JAPANESE_SPELLINGS.iter().enumerate() {
        let mut occurrences: Vec<Occurrence> = spellings
            .iter()
            .flat_map(|spelling| {
                text.visible
                    .match_indices(spelling)
                    .map(|(start, _)| Occurrence {
                        block,
                        range: start..start + spelling.len(),
                        spelling: (*spelling).to_owned(),
                        ending: "",
                    })
            })
            .collect();
        if !occurrences.is_empty() {
            occurrences.sort_by_key(|occurrence| occurrence.range.start);
            groups
                .entry(group)
                .or_default()
                .occurrences
                .extend(occurrences);
        }
    }
}

/// Collects the Katakana words. Words that differ only in long vowel marks have
/// the same key.
fn collect_katakana(block: usize, text: &Text, groups: &mut BTreeMap<String, Spellings>) {
    let mut position = 0;
    for part in text
        .visible
        .split_inclusive(|character| !is_katakana(character))
    {
        let word = part.trim_end_matches(|character| !is_katakana(character));
        let start = position;
        position += part.len();
        if word.chars().count() >= MIN_KATAKANA_LENGTH {
            let key = word
                .chars()
                .filter(|character| *character != 'ー')
                .collect();
            groups.entry(key).or_default().occurrences.push(Occurrence {
                block,
                range: start..start + word.len(),
                spelling: word.to_owned(),
                ending: "",
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        ProseKind::Paragraph,
        Rule,
        testing::{fixed_blocks, found, found_in_blocks},
    };

    #[test]
    fn the_most_frequent_spelling_wins() {
        let blocks = [
            (Paragraph, "The file name is short."),
            (Paragraph, "A filename and more filenames."),
            (Paragraph, "File names are long."),
            (Paragraph, "The filename is new."),
        ];
        assert_eq!(
            found_in_blocks(Rule::InconsistentTerm, &blocks),
            ["file name", "File names"]
        );
        let new = fixed_blocks(Rule::InconsistentTerm, &blocks);
        assert!(new.starts_with("The filename is short."));
        assert!(new.contains("Filenames are long."));
    }

    #[test]
    fn the_first_spelling_wins_a_tie() {
        let blocks = [
            (Paragraph, "Send an e-mail."),
            (Paragraph, "Read the email."),
        ];
        assert_eq!(found_in_blocks(Rule::InconsistentTerm, &blocks), ["email"]);
    }

    #[test]
    fn one_spelling_is_consistent() {
        assert_eq!(
            found(
                Rule::InconsistentTerm,
                "An email and more emails. An Email."
            ),
            [""; 0]
        );
        assert_eq!(
            found(Rule::LongVowelMark, "サーバーとサーバーを使う。"),
            [""; 0]
        );
    }

    #[test]
    fn finds_japanese_words_with_two_spellings() {
        let blocks = [
            (Paragraph, "すべての値を使う。すべて保存する。"),
            (Paragraph, "全ての値を消す。"),
        ];
        assert_eq!(
            fixed_blocks(Rule::InconsistentTerm, &blocks),
            "すべての値を使う。すべて保存する。\n\nすべての値を消す。"
        );
    }

    #[test]
    fn finds_long_vowel_marks_in_whole_words() {
        let blocks = [
            (Paragraph, "サーバーを起動する。サーバー側で動く。"),
            (Paragraph, "サーバの設定。ユーザインタフェースとユーザー。"),
        ];
        assert_eq!(found_in_blocks(Rule::LongVowelMark, &blocks), ["サーバ"]);
        // Short words with and without the mark have different meanings.
        assert_eq!(
            found(Rule::LongVowelMark, "ビルとビールのカラとカラー。"),
            [""; 0]
        );
    }
}

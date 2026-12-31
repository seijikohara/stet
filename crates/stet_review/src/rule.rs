//! The rules of the review.

use serde::{Deserialize, Serialize};

use crate::Severity;

/// A language that the review understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    /// English.
    English,
    /// Japanese.
    Japanese,
}

/// A kind of problem that the review finds.
///
/// The serialized names are part of the settings of the user, so they stay the
/// same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// A sentence with too many words or characters.
    LongSentence,
    /// A Japanese sentence with too many commas.
    ManyCommas,
    /// A word that hides a fact or judges the difficulty for the reader.
    VagueWord,
    /// A phrase with a shorter form of the same meaning.
    WordyPhrase,
    /// A verb in the passive voice.
    PassiveVoice,
    /// Two negations that a positive word can replace.
    DoubleNegative,
    /// The word "please" in an instruction.
    Please,
    /// A Japanese expression that presents a fact as a guess.
    Speculation,
    /// A Japanese particle that marks two nouns in a row.
    RepeatedParticle,
    /// A link text that does not describe the target.
    LinkText,
    /// A heading more than one level below the heading before it.
    HeadingLevel,
    /// A noun such as "login" in the place of the verb "log in".
    NounAsVerb,
    /// A word with two spellings in one document.
    InconsistentTerm,
    /// A Katakana word with and without its long vowel mark in one document.
    LongVowelMark,
    /// Polite and plain sentences in one Japanese document.
    MixedStyle,
    /// Full-width and half-width forms of the same characters in one document.
    MixedWidth,
    /// A word that the glossary of the user replaces.
    Glossary,
    /// A word that the spelling checker of the operating system does not know.
    Spelling,
}

impl Rule {
    /// All rules in the order for the settings.
    pub const ALL: [Self; 18] = [
        Self::LongSentence,
        Self::ManyCommas,
        Self::VagueWord,
        Self::WordyPhrase,
        Self::PassiveVoice,
        Self::DoubleNegative,
        Self::Please,
        Self::Speculation,
        Self::RepeatedParticle,
        Self::LinkText,
        Self::HeadingLevel,
        Self::NounAsVerb,
        Self::InconsistentTerm,
        Self::LongVowelMark,
        Self::MixedStyle,
        Self::MixedWidth,
        Self::Glossary,
        Self::Spelling,
    ];

    /// Returns the name for the settings and for a list of findings.
    pub fn title(self) -> &'static str {
        match self {
            Self::LongSentence => "Long sentences",
            Self::ManyCommas => "Many commas",
            Self::VagueWord => "Vague words",
            Self::WordyPhrase => "Wordy phrases",
            Self::PassiveVoice => "Passive voice",
            Self::DoubleNegative => "Double negatives",
            Self::Please => "“Please” in instructions",
            Self::Speculation => "Speculation",
            Self::RepeatedParticle => "Repeated particles",
            Self::LinkText => "Link texts",
            Self::HeadingLevel => "Heading levels",
            Self::NounAsVerb => "Nouns as verbs",
            Self::InconsistentTerm => "Inconsistent terms",
            Self::LongVowelMark => "Long vowel marks",
            Self::MixedStyle => "Polite and plain style",
            Self::MixedWidth => "Full-width and half-width characters",
            Self::Glossary => "Glossary",
            Self::Spelling => "Spelling",
        }
    }

    /// Returns one sentence for the settings that explains the rule.
    pub fn summary(self) -> &'static str {
        match self {
            Self::LongSentence => {
                "Finds English sentences over 25 words and Japanese sentences over 60 characters."
            }
            Self::ManyCommas => "Finds sentences with four or more commas outside lists of nouns.",
            Self::VagueWord => "Finds words such as “simply”, “easily”, “etc.”, and “適切に”.",
            Self::WordyPhrase => "Finds phrases such as “in order to” and “することができる”.",
            Self::PassiveVoice => "Finds verbs such as “is parsed” that hide who acts.",
            Self::DoubleNegative => "Finds phrases such as “not uncommon” and “ないわけではない”.",
            Self::Please => "Finds “please” before an instruction.",
            Self::Speculation => "Finds phrases such as “と思います” and “かもしれません”.",
            Self::RepeatedParticle => {
                "Finds two nouns in a row with the same particle, such as “ファイルを設定を”."
            }
            Self::LinkText => "Finds links such as “click here” and “こちら”.",
            Self::HeadingLevel => "Finds headings that skip a level.",
            Self::NounAsVerb => "Finds “to login” in the place of “to log in”.",
            Self::InconsistentTerm => {
                "Finds words with two spellings in one document, such as “email” and “e-mail”."
            }
            Self::LongVowelMark => {
                "Finds words such as “サーバ” and “サーバー” in the same document."
            }
            Self::MixedStyle => "Finds sentences that mix です・ます with である in one document.",
            Self::MixedWidth => {
                "Finds full-width letters, digits, and parentheses next to half-width ones."
            }
            Self::Glossary => "Finds the words that your glossary replaces.",
            Self::Spelling => "Finds words that the dictionaries of macOS do not contain.",
        }
    }

    /// Returns the languages of the texts that the rule reads.
    pub fn languages(self) -> &'static [Language] {
        match self {
            Self::PassiveVoice | Self::Please | Self::NounAsVerb | Self::Spelling => {
                &[Language::English]
            }
            Self::ManyCommas
            | Self::Speculation
            | Self::RepeatedParticle
            | Self::LongVowelMark
            | Self::MixedStyle
            | Self::MixedWidth => &[Language::Japanese],
            Self::LongSentence
            | Self::VagueWord
            | Self::WordyPhrase
            | Self::DoubleNegative
            | Self::LinkText
            | Self::HeadingLevel
            | Self::InconsistentTerm
            | Self::Glossary => &[Language::English, Language::Japanese],
        }
    }

    /// Returns the importance of the findings of the rule.
    pub fn severity(self) -> Severity {
        match self {
            Self::LongSentence
            | Self::ManyCommas
            | Self::VagueWord
            | Self::WordyPhrase
            | Self::PassiveVoice
            | Self::Please
            | Self::Speculation => Severity::Suggestion,
            Self::DoubleNegative
            | Self::RepeatedParticle
            | Self::LinkText
            | Self::HeadingLevel
            | Self::NounAsVerb
            | Self::InconsistentTerm
            | Self::LongVowelMark
            | Self::MixedStyle
            | Self::MixedWidth
            | Self::Glossary
            | Self::Spelling => Severity::Warning,
        }
    }
}

//! The results of a review.

use std::ops::Range;

use crate::Rule;

/// A problem in the text, with an explanation and a way to fix it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The position in the document, in bytes.
    pub range: Range<usize>,
    /// The rule that found the problem.
    pub rule: Rule,
    /// The importance of the problem.
    pub severity: Severity,
    /// Explains what is wrong.
    pub reason: String,
    /// Explains how to fix it.
    pub advice: String,
    /// The changes that fix the problem. The user selects one of them. The list
    /// is empty if only the writer can decide on the new text.
    pub replacements: Vec<Replacement>,
}

/// A change of the document that fixes a problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    /// The bytes of the document to replace. The range can differ from the range
    /// of the finding, for example to remove the space after a word.
    pub range: Range<usize>,
    /// The new text. An empty text removes the range.
    pub text: String,
}

/// The importance of a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The text is correct, but another text is easier to read.
    Suggestion,
    /// The text is inconsistent, ambiguous, or against the glossary.
    Warning,
}

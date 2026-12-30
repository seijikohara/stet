//! The choices of the user.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::Rule;

/// The choices of the user for a review. The default enables every rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The rules that find nothing.
    pub disabled: BTreeSet<Rule>,
    /// The words that the user replaces.
    pub glossary: Vec<Term>,
}

/// An entry of the glossary.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Term {
    /// The word to avoid. Upper and lower case are the same.
    pub avoid: String,
    /// The word to write. If the text is empty, the finding has no replacement.
    pub prefer: String,
}

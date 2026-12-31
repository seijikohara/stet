//! Reviews English and Japanese prose, such as the text of a technical document.
//!
//! The crate does not read Markdown. The caller finds the blocks of text and
//! tells which parts of a block are syntax or code:
//!
//! 1. Create one [`Prose`] for each paragraph, heading, list item, and table
//!    cell. Leave out code blocks, front matter, and quotations.
//! 2. Add a [`Span`] for each part that is not plain text, such as `**`, inline
//!    code, and the text of a link. All positions are bytes in the document.
//! 3. Call [`review`] with all blocks of the document, because some rules compare
//!    the blocks. The function is fast, but call it outside the main thread for
//!    long documents.
//! 4. Show each [`Finding`] at its range. [`Finding::reason`] explains the
//!    problem, and [`Finding::advice`] explains how to fix it.
//! 5. To fix the problem, replace the bytes of one [`Replacement`] in the
//!    document. The positions of the other findings are then out of date.
//! 6. For the rule [`Rule::Spelling`], pass each [`SpellingText`] to a spelling checker,
//!    and create the findings from its [`UnknownWord`]s. [`review`] has no dictionary.
//!
//! [`Settings`] contains the choices of the user. [`Rule::ALL`] lists the rules
//! for a settings page.

#![forbid(unsafe_code)]

mod dictionary;
mod english;
mod finding;
mod glossary;
mod japanese;
mod passive;
mod prose;
mod rule;
mod script;
mod sentence;
mod settings;
mod spelling;
mod structure;
mod style;
#[cfg(test)]
mod testing;
mod text;
mod width;
mod word;

pub use dictionary::{SpellingText, UnknownWord};
pub use finding::{Finding, Replacement, Severity};
pub use prose::{Prose, ProseKind, Span, SpanKind};
pub use rule::{Language, Rule};
pub use settings::{Settings, Term};

use crate::{script::is_japanese, text::Text};

/// Reviews all blocks of a document, and returns the findings in the order of
/// their positions.
///
/// The blocks must be in the order of the document. The function reads only
/// English and Japanese. It finds nothing in code and in URLs that have a
/// [`SpanKind::Literal`] span.
pub fn review(prose: &[Prose<'_>], settings: &Settings) -> Vec<Finding> {
    let texts: Vec<Text> = prose.iter().map(Text::new).collect();
    let mut findings = Vec::new();
    for text in &texts {
        if is_japanese(&text.visible) {
            japanese::review(text, &mut findings);
        } else {
            english::review(text, &mut findings);
        }
        structure::review_links(text, &mut findings);
        glossary::review(text, &settings.glossary, &mut findings);
    }
    structure::review_headings(&texts, &mut findings);
    spelling::review(&texts, &mut findings);
    style::review(&texts, &mut findings);
    width::review(&texts, &mut findings);

    findings.retain(|finding| !settings.disabled.contains(&finding.rule));
    remove_covered(&mut findings);
    findings.sort_by_key(|finding| (finding.range.start, finding.range.end, finding.rule));
    findings
}

/// Removes the findings about the spelling of a word that the glossary replaces.
/// The user decided on the spelling.
fn remove_covered(findings: &mut Vec<Finding>) {
    let words: Vec<_> = findings
        .iter()
        .filter(|finding| finding.rule == Rule::Glossary)
        .map(|finding| finding.range.clone())
        .collect();
    findings.retain(|finding| {
        let is_spelling = matches!(finding.rule, Rule::InconsistentTerm | Rule::LongVowelMark);
        !is_spelling
            || !words
                .iter()
                .any(|word| word.start < finding.range.end && finding.range.start < word.end)
    });
}

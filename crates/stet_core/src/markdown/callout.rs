//! The callouts that the parser does not know, such as `> [!info]- Title`.
//!
//! The parser reads the first line of such a callout as the start of a paragraph. The
//! module gives the parser a heading with the same length instead. The lines below then
//! have the same meaning as below `> [!NOTE]`, and all positions stay the same.

use std::{borrow::Cow, ops::Range, sync::LazyLock};

use pulldown_cmark::{BlockQuoteKind, Event, Options, Parser, Tag};
use regex::Regex;

use super::block::Callout;

/// The name, and the sign of Obsidian that folds or unfolds the callout. Stet shows every
/// callout unfolded.
static MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[!(?<name>[\p{L}\p{N}_-]+)\][+-]?(?:[ \t]|\r?\n|$)")
        .expect("the expression is valid")
});

/// The first line of a callout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Heading {
    pub(super) callout: Callout,
    pub(super) name: String,
    /// The bytes of the brackets, and of the sign after them.
    pub(super) mark: Range<usize>,
}

/// Returns the first lines of the callouts that the parser does not know.
pub(super) fn find(text: &str, options: Options) -> Vec<Heading> {
    // Most documents need only one pass of the parser.
    if !text.contains("[!") {
        return Vec::new();
    }
    let mut quote = None;
    let mut headings = Vec::new();
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        let is_quote = matches!(event, Event::Start(Tag::BlockQuote(None)));
        let start = std::mem::replace(&mut quote, is_quote.then_some(range.start));
        // Only the first line of a quote can have the name. A line of `-` signs below the
        // name makes a heading.
        if start.is_some_and(|start| !text[start..range.start].contains('\n'))
            && matches!(event, Event::Start(Tag::Paragraph | Tag::Heading { .. }))
        {
            headings.extend(heading(text, range.start));
        }
    }
    headings
}

fn heading(text: &str, start: usize) -> Option<Heading> {
    let mark = MARK.captures(&text[start..])?;
    let callout = kind(&mark["name"]);
    let name = if callout == Callout::Other {
        capitalized(&mark["name"])
    } else {
        name(callout).to_owned()
    };
    Some(Heading {
        callout,
        name,
        mark: start..start + mark[0].trim_ascii_end().len(),
    })
}

/// Replaces the names of the callouts with the sign of a heading.
pub(super) fn as_headings<'a>(text: Cow<'a, str>, headings: &[Heading]) -> Cow<'a, str> {
    if headings.is_empty() {
        return text;
    }
    let mut text = text.into_owned();
    for heading in headings {
        let spaces = " ".repeat(heading.mark.len() - 1);
        text.replace_range(heading.mark.clone(), &format!("#{spaces}"));
    }
    Cow::Owned(text)
}

/// Returns the kind of a callout by its name in the document.
fn kind(name: &str) -> Callout {
    let known = [
        Callout::Note,
        Callout::Tip,
        Callout::Important,
        Callout::Warning,
        Callout::Caution,
    ];
    known
        .into_iter()
        .find(|callout| self::name(*callout).eq_ignore_ascii_case(name))
        .unwrap_or(Callout::Other)
}

/// Returns the word that the reader sees at the start of a callout of GitHub.
pub(super) const fn name(callout: Callout) -> &'static str {
    match callout {
        Callout::Note => "Note",
        Callout::Tip => "Tip",
        Callout::Important => "Important",
        Callout::Warning => "Warning",
        Callout::Caution => "Caution",
        Callout::Other => "Callout",
    }
}

fn capitalized(name: &str) -> String {
    let name = name.to_lowercase();
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

pub(super) const fn known(kind: BlockQuoteKind) -> Callout {
    match kind {
        BlockQuoteKind::Note => Callout::Note,
        BlockQuoteKind::Tip => Callout::Tip,
        BlockQuoteKind::Important => Callout::Important,
        BlockQuoteKind::Warning => Callout::Warning,
        BlockQuoteKind::Caution => Callout::Caution,
    }
}

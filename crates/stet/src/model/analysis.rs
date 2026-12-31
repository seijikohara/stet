//! The review, the outline, and the length of a document.

use std::{ops::Range, path::Path, sync::Arc};

use stet_core::{
    library::Page,
    markdown::{Block, BlockKind, Container, LinkKind, Markdown, Style},
    statistics::Statistics,
};
use stet_review::{Finding, Prose, ProseKind, Rule, Span, SpanKind, SpellingText, Term, review};

use super::{change::TextChange, kept::Decision};
use crate::settings::Values;

/// The information about one version of a document.
#[derive(Clone, Debug)]
pub struct Analysis {
    pub page: Arc<Page>,
    pub statistics: Statistics,
    pub notes: Vec<Note>,
    /// The paragraphs for the spelling checker. Without the check, the list is empty.
    pub spelling: Vec<SpellingText>,
}

/// A finding of the review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub finding: Finding,
    /// The identity of the place, for the decision to keep it.
    pub decision: Decision,
    /// Whether the user decided to keep the text.
    pub is_kept: bool,
    /// The language of an unknown word. The other findings have no language.
    pub language: Option<String>,
}

impl Note {
    /// Describes a finding in a document.
    pub fn new(finding: Finding, text: &str, markdown: &Markdown) -> Self {
        let block = markdown.range(markdown.block_at(finding.range.start));
        Self {
            decision: Decision::new(text, &block, &finding),
            finding,
            is_kept: false,
            language: None,
        }
    }
}

/// What the user has to do. Each kind has its own mark in the margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// Remove the text.
    Delete,
    /// Write another text.
    Replace,
    /// Divide a long sentence.
    Split,
    /// Decide on the text. The review knows no replacement.
    Check,
}

impl NoteKind {
    /// All kinds in the order of the list.
    pub const ALL: [Self; 4] = [Self::Delete, Self::Replace, Self::Split, Self::Check];

    /// Returns the name of the kind for a filter.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Delete => "Delete",
            Self::Replace => "Replace",
            Self::Split => "Split",
            Self::Check => "Check",
        }
    }
}

impl Note {
    pub fn kind(&self) -> NoteKind {
        let replacements = &self.finding.replacements;
        match self.finding.rule {
            Rule::LongSentence | Rule::ManyCommas => NoteKind::Split,
            // The replacements arrive when the card opens.
            Rule::Spelling => NoteKind::Replace,
            _ if replacements.is_empty() => NoteKind::Check,
            _ if replacements.iter().all(|new| new.text.is_empty()) => NoteKind::Delete,
            _ => NoteKind::Replace,
        }
    }

    /// Returns the note after a change of the text, unless the change is in the
    /// finding.
    pub fn after(&self, change: &TextChange) -> Option<Self> {
        let mut note = self.clone();
        note.finding.range = change.outside(&note.finding.range)?;
        for replacement in &mut note.finding.replacements {
            replacement.range = change.outside(&replacement.range)?;
        }
        Some(note)
    }
}

/// The settings that a review needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    settings: stet_review::Settings,
    reviews_english: bool,
    reviews_japanese: bool,
    checks_spelling: bool,
}

impl Options {
    pub fn new(values: &Values) -> Self {
        Self {
            settings: values.review.clone(),
            reviews_english: values.reviews_english,
            reviews_japanese: values.reviews_japanese,
            checks_spelling: values.checks_spelling,
        }
    }

    pub fn checks_spelling(&self) -> bool {
        self.checks_spelling
    }

    pub fn glossary(&self) -> &[Term] {
        &self.settings.glossary
    }
}

/// Reads a document. The function takes some milliseconds for a long text, so call it
/// in the background.
pub fn analyze(path: &Path, text: &str, markdown: &Markdown, options: &Options) -> Analysis {
    let mut prose = prose(text, markdown);
    let spelling = if options.checks_spelling {
        prose.iter().filter_map(SpellingText::new).collect()
    } else {
        Vec::new()
    };
    prose.retain(|prose| {
        if is_japanese(prose.text) {
            options.reviews_japanese
        } else {
            options.reviews_english
        }
    });
    let notes = review(&prose, &options.settings)
        .into_iter()
        .map(|finding| Note::new(finding, text, markdown))
        .collect();
    Analysis {
        page: Arc::new(Page::new(path, text, markdown)),
        statistics: Statistics::of(markdown, &(0..text.len())),
        notes,
        spelling,
    }
}

/// Returns whether the text has kana. A Chinese text and a table of kanji have none.
fn is_japanese(text: &str) -> bool {
    text.contains(|character| matches!(character, '\u{3041}'..='\u{30FF}'))
}

/// Returns the parts of a document that a person wrote as text. The quotations belong
/// to another author.
fn prose<'a>(text: &'a str, markdown: &Markdown) -> Vec<Prose<'a>> {
    let blocks = markdown.blocks().iter().enumerate();
    blocks
        .filter(|(_, block)| !is_quotation(block))
        .flat_map(|(index, block)| {
            let start = markdown.range(index).start;
            let kind = match block.kind {
                BlockKind::Heading(level) => ProseKind::Heading { level },
                BlockKind::Table(_) => ProseKind::TableCell,
                _ if block.item().is_some() => ProseKind::ListItem,
                _ => ProseKind::Paragraph,
            };
            block.text_ranges().into_iter().map(move |range| {
                let absolute = start + range.start..start + range.end;
                Prose {
                    spans: spans(block, &range, start),
                    ..Prose::new(kind, absolute.start, &text[absolute])
                }
            })
        })
        .collect()
}

fn is_quotation(block: &Block) -> bool {
    block
        .containers
        .iter()
        .any(|container| matches!(container, Container::Quote { callout: None }))
}

/// Returns the parts of `part` that are not plain text. `start` is the position of the
/// block in the document.
fn spans(block: &Block, part: &Range<usize>, start: usize) -> Vec<Span> {
    let mut result = Vec::new();
    let mut add = |range: Range<usize>, kind| {
        let range = range.start.max(part.start)..range.end.min(part.end);
        if range.start < range.end {
            result.push(Span {
                range: start + range.start..start + range.end,
                kind,
            });
        }
    };
    for mark in &block.marks {
        add(mark.clone(), SpanKind::Syntax);
    }
    for span in &block.spans {
        let (range, content) = (span.range.clone(), span.content.clone());
        let content_kind = match &span.style {
            Style::Strong | Style::Emphasis | Style::Strikethrough | Style::Escape => None,
            Style::Code | Style::Entity(_) => Some(SpanKind::Literal),
            Style::Link(link) if link.kind == LinkKind::Automatic => Some(SpanKind::Literal),
            Style::Link(_) => Some(SpanKind::Link),
            Style::Image(_) | Style::FootnoteReference | Style::Html => Some(SpanKind::Syntax),
            Style::HardBreak => {
                add(range, SpanKind::LineBreak);
                continue;
            }
        };
        add(range.start..content.start, SpanKind::Syntax);
        add(content.end..range.end, SpanKind::Syntax);
        if let Some(kind) = content_kind {
            add(content, kind);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(text: &str, values: &Values) -> Vec<(String, Rule, NoteKind)> {
        let markdown = Markdown::parse(text);
        let analysis = analyze(Path::new("a.md"), text, &markdown, &Options::new(values));
        analysis
            .notes
            .iter()
            .map(|note| {
                let found = text[note.finding.range.clone()].to_owned();
                (found, note.finding.rule, note.kind())
            })
            .collect()
    }

    #[test]
    fn reviews_only_the_text_of_the_author() {
        let text = "\
# Set up

You can simply run `simply` with [simply](https://simply.example.com).

> The quoted person says simply.

> [!NOTE]
> A note can say simply.

```sh
simply
```

| Name | Use |
| --- | --- |
| one | simply |
";
        let found = notes(text, &Values::default());
        let vague: Vec<_> = found
            .iter()
            .filter(|(_, rule, _)| *rule == Rule::VagueWord)
            .collect();
        assert_eq!(vague.len(), 4, "{found:?}");
    }

    #[test]
    fn the_kind_follows_the_replacements() {
        let text = "Do this in order to simply start.\n\nThe scheduler starts the job, writes the \
                    output to a log on the disk, keeps the last ten copies of the log, and sends \
                    a message to the owner of the job when the command fails.\n";
        let found = notes(text, &Values::default());
        let kind = |rule| {
            let note = found.iter().find(|(_, found, _)| *found == rule);
            note.map(|(_, _, kind)| *kind)
        };
        assert_eq!(kind(Rule::WordyPhrase), Some(NoteKind::Replace));
        assert_eq!(kind(Rule::VagueWord), Some(NoteKind::Delete));
        assert_eq!(kind(Rule::LongSentence), Some(NoteKind::Split));
    }

    #[test]
    fn the_settings_select_the_languages() {
        let text = "You can simply start.\n\n設定を変更することができる。\n";
        let count = |reviews_english, reviews_japanese| {
            let values = Values {
                reviews_english,
                reviews_japanese,
                ..Values::default()
            };
            notes(text, &values).len()
        };
        assert_eq!(count(true, true), 2);
        assert_eq!(count(true, false), 1);
        assert_eq!(count(false, true), 1);
        assert_eq!(count(false, false), 0);
    }

    #[test]
    fn a_note_moves_with_its_text() {
        let old = "You can simply start.";
        let markdown = Markdown::parse(old);
        let options = Options::new(&Values::default());
        let note = analyze(Path::new("a.md"), old, &markdown, &options).notes[0].clone();
        let new = "Now you can simply start.";
        let moved = note.after(&TextChange::between(old, new)).unwrap();
        assert_eq!(&new[moved.finding.range.clone()], "simply");
        let new = "You can simple start.";
        assert_eq!(note.after(&TextChange::between(old, new)), None);
    }
}

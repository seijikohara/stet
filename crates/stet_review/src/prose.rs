//! The text that a caller passes to the review.

use std::ops::Range;

/// A block of text in a document, such as a paragraph.
///
/// `text` is the source of the block, including its Markdown syntax. `spans`
/// tells the review which parts are not prose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prose<'a> {
    /// The source text at `range`.
    pub text: &'a str,
    /// The position in the document, in bytes.
    pub range: Range<usize>,
    /// The role of the block.
    pub kind: ProseKind,
    /// The parts with a special meaning. Their positions are bytes in the
    /// document. The review ignores a span that does not fit `text`.
    pub spans: Vec<Span>,
}

impl<'a> Prose<'a> {
    /// Creates a block without spans that starts at a position in the document.
    pub fn new(kind: ProseKind, start: usize, text: &'a str) -> Self {
        Self {
            text,
            range: start..start + text.len(),
            kind,
            spans: Vec::new(),
        }
    }
}

/// The role of a block of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProseKind {
    /// A paragraph outside a list.
    Paragraph,
    /// A heading.
    Heading {
        /// The level from 1 to 6.
        level: u8,
    },
    /// A paragraph of a list item. Items without other blocks between them are
    /// one list.
    ListItem,
    /// A cell of a table.
    TableCell,
}

/// A part of a block with a special meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The position in the document, in bytes.
    pub range: Range<usize>,
    /// The meaning of the part.
    pub kind: SpanKind,
}

/// The meaning of a part of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpanKind {
    /// Syntax that the reader does not see, such as `**`, the address of a link,
    /// the marker of a quotation, an image, or an HTML tag.
    Syntax,
    /// Text that is not prose, such as inline code or a URL. It counts as one
    /// word, and the review does not read it.
    Literal,
    /// A hard line break. It ends a sentence.
    LineBreak,
    /// The visible text of a link. It can contain other spans.
    Link,
}

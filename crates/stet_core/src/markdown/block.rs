//! The parts of a document. All ranges are relative to the start of the block.

use std::ops::Range;

use crate::text;

/// One or more complete lines of the document.
///
/// Two equal blocks look the same, whatever their positions in the document are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// The lines, with their line breaks.
    pub source: String,
    /// The kind of the block.
    pub kind: BlockKind,
    /// The quotes, the list items, and the footnotes around the block. The
    /// outermost one is the first.
    pub containers: Vec<Container>,
    /// The marks of the block and of its containers, such as `## `, `> `, `- `,
    /// and a code fence. The ranges are in the order of the text.
    pub marks: Vec<Range<usize>>,
    /// The formatted parts of the text. An outer span comes before its inner
    /// spans.
    pub spans: Vec<Span>,
}

/// The kind of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    /// The YAML lines at the start of the document, with their `---` lines.
    FrontMatter,
    /// A paragraph, or the text of a list item. An empty list item has an empty
    /// paragraph.
    Paragraph,
    /// A heading with a level from 1 to 6.
    Heading(u8),
    /// A code block.
    Code(Code),
    /// A table.
    Table(Table),
    /// A block of HTML.
    Html,
    /// A horizontal rule.
    Rule,
    /// The line `[!NOTE]` or `[!info]- Title` at the start of a callout.
    CalloutTitle(CalloutTitle),
    /// The destination of the reference links.
    Definition(Definition),
    /// One empty line.
    Blank,
}

/// A code block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// The first word after the opening fence.
    pub language: Option<String>,
    /// Whether the block has fences. The other blocks have an indentation.
    pub is_fenced: bool,
    /// The code of each line, without the indentation of the block and without
    /// the line break.
    pub lines: Vec<Range<usize>>,
}

/// A table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// The alignment of each column.
    pub alignments: Vec<Alignment>,
    /// The text of the cells, without the white space around it. The header is
    /// the first row. Every row has a cell for each column.
    pub rows: Vec<Vec<Range<usize>>>,
}

/// The alignment of a column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    /// The table does not specify an alignment.
    #[default]
    None,
    /// `:---`
    Left,
    /// `:---:`
    Center,
    /// `---:`
    Right,
}

/// The destination of the reference links with one label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    /// The label between the brackets.
    pub label: String,
    /// The URL or the path.
    pub target: String,
    /// The bytes of the target.
    pub destination: Range<usize>,
}

/// A block that contains other blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Container {
    /// A quote, or a callout such as `> [!NOTE]`.
    Quote {
        /// The kind of the callout.
        callout: Option<Callout>,
    },
    /// A list item.
    Item(Item),
    /// The text of a footnote.
    Footnote {
        /// The label after the `^`.
        label: String,
        /// The mark `[^1]: ` when the footnote starts in this block.
        marker: Option<Range<usize>>,
    },
}

/// A list item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The number that the reader sees. The number in the text can differ. The
    /// items of a bulleted list have no number.
    pub number: Option<u64>,
    /// Whether the item is the first one of its list.
    pub is_first: bool,
    /// The state of the checkbox.
    pub task: Option<bool>,
    /// The mark when the item starts in this block, with the white space and the
    /// checkbox after it. The UI draws a bullet, a number, or a checkbox instead.
    pub marker: Option<Range<usize>>,
}

/// The kind of a callout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are the words in the document")]
pub enum Callout {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
    /// A callout that GitHub does not know, such as `> [!info]`.
    Other,
}

/// The first line of a callout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalloutTitle {
    /// The kind of the callout.
    pub callout: Callout,
    /// The name of the callout with a capital letter, such as `Info`.
    pub name: String,
    /// The bytes of the text after the name. The reader sees a text that is not empty
    /// instead of the name.
    pub text: Range<usize>,
}

/// A formatted part of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The bytes of the span, with its marks.
    pub range: Range<usize>,
    /// The bytes that stay visible when the marks are hidden. The marks are the
    /// other bytes of `range`.
    pub content: Range<usize>,
    /// The format.
    pub style: Style,
}

/// The format of a span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Style {
    /// `**text**`
    Strong,
    /// `*text*`
    Emphasis,
    /// `~~text~~`
    Strikethrough,
    /// `` `text` ``
    Code,
    /// A link. The content is the text of the link.
    Link(Link),
    /// An image. The content is the alternative text.
    Image(Link),
    /// `[^label]`. The content is the label.
    FootnoteReference,
    /// An HTML tag or an HTML comment.
    Html,
    /// `\*`. The content is the character after the backslash.
    Escape,
    /// `&amp;`. The reader sees another text than the content.
    Entity(String),
    /// A backslash or white space that forces a line break. The content is empty.
    HardBreak,
}

/// The destination of a link or of an image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The notation of the link.
    pub kind: LinkKind,
    /// The URL, the path, or the name of the page. A target of the kind
    /// [`LinkKind::Wiki`] can end with `#heading`.
    pub target: String,
    /// The text that the reader sees below the pointer.
    pub title: Option<String>,
    /// The bytes of the target. A reference link has its target in a
    /// [`Definition`].
    pub destination: Option<Range<usize>>,
}

/// The notation of a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// `[text](target)`
    Inline,
    /// `[text][label]`, `[label][]`, or `[label]`
    Reference,
    /// `<https://example.com>` or `https://example.com`
    Automatic,
    /// `[[page]]` or `[[page|text]]`
    Wiki,
}

impl Block {
    /// Returns the lines without their line breaks. The last block of a document
    /// can be an empty line, and it returns one empty range.
    pub fn lines(&self) -> Vec<Range<usize>> {
        if self.source.is_empty() {
            return std::iter::once(0..0).collect();
        }
        text::lines(&self.source).collect()
    }

    /// Returns whether a line has no place in the finished form, such as a code
    /// fence, the second line of a table, or the line below a heading.
    pub fn is_mark_line(&self, line: &Range<usize>) -> bool {
        let has_mark_lines = match self.kind {
            BlockKind::Code(_) | BlockKind::Table(_) | BlockKind::FrontMatter => true,
            BlockKind::Heading(_) => line.start > 0,
            _ => false,
        };
        has_mark_lines
            && self
                .marks
                .iter()
                .any(|mark| mark.end >= line.end && mark.start < line.end)
            && self.unmarked(line.clone()).is_none()
    }

    /// Returns the bytes of the parts with formatted text: the paragraph, the
    /// heading, the title of a callout, or each cell of the table. The other kinds have
    /// no such part.
    pub fn text_ranges(&self) -> Vec<Range<usize>> {
        match &self.kind {
            BlockKind::Paragraph | BlockKind::Heading(_) => {
                let range = text::trimmed(&self.source, 0..self.source.len());
                self.unmarked(range).into_iter().collect()
            }
            BlockKind::Table(table) => table.rows.concat(),
            BlockKind::CalloutTitle(title) if !title.text.is_empty() => vec![title.text.clone()],
            _ => Vec::new(),
        }
    }

    /// Returns the finished form of the formatted text. The cells of a table have a
    /// tab character between them.
    pub fn visible_text(&self) -> String {
        self.text_ranges()
            .into_iter()
            .map(|range| self.present(range, false).text)
            .collect::<Vec<_>>()
            .join("\t")
    }

    /// Returns the part of `range` between the marks at its start and the marks
    /// at its end.
    fn unmarked(&self, range: Range<usize>) -> Option<Range<usize>> {
        let mut result = range;
        for mark in &self.marks {
            if mark.start <= result.start {
                result.start = result.start.max(mark.end);
            }
        }
        for mark in self.marks.iter().rev() {
            if mark.end >= result.end {
                result.end = result.end.min(mark.start);
            }
        }
        (result.start < result.end).then_some(result)
    }

    /// Returns the innermost list item around the block.
    pub fn item(&self) -> Option<&Item> {
        self.containers
            .iter()
            .rev()
            .find_map(|container| match container {
                Container::Item(item) => Some(item),
                _ => None,
            })
    }

    /// Returns the innermost span that contains `range` and that `matches`
    /// accepts.
    pub fn span_around(
        &self,
        range: &Range<usize>,
        matches: impl Fn(&Style) -> bool,
    ) -> Option<&Span> {
        self.spans.iter().rev().find(|span| {
            span.range.start <= range.start && range.end <= span.range.end && matches(&span.style)
        })
    }
}

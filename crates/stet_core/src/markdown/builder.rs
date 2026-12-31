//! Converts the events of the parser to blocks.
//!
//! Every line of the text belongs to one block. The parser reports only the lines
//! with content, so the builder adds the empty lines and the definitions.

use std::{borrow::Cow, iter::Peekable, ops::Range, vec};

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};

use super::{
    block::{
        Alignment, Block, BlockKind, CalloutTitle, Code, Container, Item, Link, LinkKind, Span,
        Style, Table,
    },
    callout::{self, Heading},
    inline,
};
use crate::text;

/// The columns that a tab character aligns to.
const TAB_WIDTH: usize = 4;

/// The indentation of the text of a footnote, and of a code block without fences.
const DEEP_INDENTATION: usize = 4;

/// The end of front matter, apart from the line that starts it.
const FRONT_MATTER_ENDS: [&str; 2] = ["---", "..."];

/// A container whose end the parser did not report yet.
#[derive(Debug)]
struct Open {
    container: Container,
    /// The position of the mark in the text.
    start: usize,
    /// The column where the content of an item or a footnote starts.
    content_column: usize,
}

/// A list whose end the parser did not report yet.
#[derive(Debug)]
struct List {
    first_number: Option<u64>,
    items: u64,
}

/// A block whose end the parser did not report yet.
#[derive(Debug)]
struct Leaf {
    kind: BlockKind,
    /// The start of the first line.
    line_start: usize,
    /// The start of the content.
    start: usize,
    /// The end of the last inline part.
    inline_end: usize,
    spans: Vec<Span>,
    /// The indexes of the spans whose end the parser did not report yet.
    open_spans: Vec<usize>,
}

pub(super) struct Builder<'a> {
    text: &'a str,
    /// The definitions of the reference links, in the order of the text.
    definitions: Peekable<vec::IntoIter<(Range<usize>, String)>>,
    /// The first lines of the callouts that the parser does not know, in the order of the
    /// text. The parser reports them as headings.
    callouts: Vec<Heading>,
    /// The start of the first line that has no block yet.
    next_line: usize,
    containers: Vec<Open>,
    lists: Vec<List>,
    leaf: Option<Leaf>,
    blocks: Vec<Block>,
}

/// Returns the extensions of CommonMark that a document can use.
pub(super) fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM
        | Options::ENABLE_WIKILINKS
}

/// Returns the blocks of a text.
pub(super) fn blocks(text: &str) -> Vec<Block> {
    let front_matter = front_matter_end(text).unwrap_or(0);
    let parsed = with_line_feeds(&text[front_matter..]);
    let mut callouts = callout::find(&parsed, options());
    let parsed = callout::as_headings(parsed, &callouts);
    for callout in &mut callouts {
        callout.mark = callout.mark.start + front_matter..callout.mark.end + front_matter;
    }
    let events = Parser::new_ext(&parsed, options()).into_offset_iter();
    let in_text = |range: &Range<usize>| range.start + front_matter..range.end + front_matter;
    let mut definitions = events
        .reference_definitions()
        .iter()
        .map(|(_, definition)| (in_text(&definition.span), definition.dest.to_string()))
        .collect::<Vec<_>>();
    definitions.sort_unstable_by_key(|(range, _)| range.start);

    let mut builder = Builder {
        text,
        definitions: definitions.into_iter().peekable(),
        callouts,
        next_line: 0,
        containers: Vec::new(),
        lists: Vec::new(),
        leaf: None,
        blocks: Vec::new(),
    };
    if front_matter > 0 {
        builder.push_front_matter(front_matter);
    }
    for (event, range) in events {
        builder.handle(event, in_text(&range));
    }
    builder.close_implicit_paragraph();
    builder.fill_to(text.len());
    if text.is_empty() || text.ends_with(['\n', '\r']) {
        builder.push(
            BlockKind::Blank,
            text.len()..text.len(),
            Vec::new(),
            Vec::new(),
        );
    }
    builder.blocks
}

/// Replaces each `\r` that has no `\n` after it. The parser can lose the text
/// after such a line break. All positions stay the same.
pub(super) fn with_line_feeds(text: &str) -> Cow<'_, str> {
    let is_affected = text
        .match_indices('\r')
        .any(|(index, _)| !text[index + 1..].starts_with('\n'));
    if !is_affected {
        return Cow::Borrowed(text);
    }
    let mut characters = text.chars().peekable();
    let mut result = String::with_capacity(text.len());
    while let Some(character) = characters.next() {
        let is_alone = character == '\r' && characters.peek() != Some(&'\n');
        result.push(if is_alone { '\n' } else { character });
    }
    Cow::Owned(result)
}

/// Returns the position after the front matter.
fn front_matter_end(text: &str) -> Option<usize> {
    let mut lines = text::lines(text).map(|line| (text[line.clone()].trim_ascii_end(), line.end));
    let (opening, _) = lines.next()?;
    if opening != "---" {
        return None;
    }
    let (first, first_end) = lines.next()?;
    // Two rules with nothing between them are not front matter.
    if first.is_empty() || FRONT_MATTER_ENDS.contains(&first) {
        return (!first.is_empty()).then(|| text::after_break(text, first_end));
    }
    lines
        .find(|(line, _)| FRONT_MATTER_ENDS.contains(line))
        .map(|(_, end)| text::after_break(text, end))
}

impl Builder<'_> {
    fn handle(&mut self, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag, range),
            Event::Text(text) => {
                let source = &self.text[range.clone()];
                let has_backslash = self.text[..range.start].ends_with('\\');
                let leaf = self.inline_leaf(&range);
                if *text != *source {
                    leaf.push_span(
                        range.clone(),
                        range.clone(),
                        Style::Entity(text.into_string()),
                    );
                } else if has_backslash
                    && leaf.inline_end < range.start
                    && let Some(escaped) = source.chars().next()
                {
                    let content = range.start..range.start + escaped.len_utf8();
                    leaf.push_span(range.start - 1..content.end, content, Style::Escape);
                }
                leaf.inline_end = range.end;
            }
            Event::Code(_) => {
                let range = self.without_space(range);
                let content = inline::code_content(self.text, &range);
                self.push_inline(range, content.clone(), Style::Code);
                self.escape_bars(&content);
            }
            Event::InlineHtml(_) => self.push_inline(range.clone(), range, Style::Html),
            Event::FootnoteReference(_) => {
                let content = inline::between(self.text, &range, "[^", "]");
                self.push_inline(range, content, Style::FootnoteReference);
            }
            Event::HardBreak => {
                let end = text::line_end(self.text, range.start);
                self.push_inline(range.start..end, end..end, Style::HardBreak);
            }
            Event::SoftBreak => self.inline_leaf(&range).inline_end = range.end,
            Event::Rule => {
                self.begin(BlockKind::Rule, range.start);
                self.finish_leaf(range.end);
            }
            Event::TaskListMarker(is_done) => {
                if let Some(Container::Item(item)) =
                    self.containers.last_mut().map(|open| &mut open.container)
                {
                    item.task = Some(is_done);
                }
            }
            // The kind of the leaf already describes the other events.
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::BlockQuote(kind) => {
                let callout = kind.map(callout::known);
                self.open(Container::Quote { callout }, range.start);
                self.set_callout();
            }
            Tag::List(first_number) => {
                self.close_implicit_paragraph();
                self.lists.push(List {
                    first_number,
                    items: 0,
                });
            }
            Tag::Item => {
                let Some(list) = self.lists.last_mut() else {
                    return;
                };
                let item = Item {
                    number: list.first_number.map(|number| number + list.items),
                    is_first: list.items == 0,
                    task: None,
                    marker: None,
                };
                list.items += 1;
                self.open(Container::Item(item), range.start);
            }
            Tag::FootnoteDefinition(label) => {
                let label = label.into_string();
                let marker = None;
                self.open(Container::Footnote { label, marker }, range.start);
            }
            Tag::Paragraph => self.begin(BlockKind::Paragraph, range.start),
            Tag::Heading { level, .. } => {
                let kind = match self.callout_at(range.start) {
                    // The end of the block completes the text.
                    Some(heading) => BlockKind::CalloutTitle(CalloutTitle {
                        callout: heading.callout,
                        name: heading.name.clone(),
                        text: 0..0,
                    }),
                    None => BlockKind::Heading(heading_level(level)),
                };
                self.begin(kind, range.start);
            }
            Tag::CodeBlock(kind) => {
                let (language, is_fenced) = match &kind {
                    CodeBlockKind::Fenced(info) => (info.split_whitespace().next(), true),
                    CodeBlockKind::Indented => (None, false),
                };
                let code = Code {
                    language: language.map(str::to_owned),
                    is_fenced,
                    lines: Vec::new(),
                };
                self.begin(BlockKind::Code(code), range.start);
            }
            Tag::HtmlBlock => self.begin(BlockKind::Html, range.start),
            Tag::Table(alignments) => {
                let table = Table {
                    alignments: alignments.into_iter().map(alignment).collect(),
                    rows: Vec::new(),
                };
                self.begin(BlockKind::Table(table), range.start);
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(table) = self.table() {
                    table.rows.push(Vec::new());
                }
            }
            Tag::TableCell => {
                let cell = text::trimmed(self.text, range.clone());
                let Some(leaf) = &mut self.leaf else {
                    return;
                };
                leaf.inline_end = range.start;
                let cell = leaf.relative(&cell);
                if let Some(row) = self.table().and_then(|table| table.rows.last_mut()) {
                    row.push(cell);
                }
            }
            Tag::Strong | Tag::Emphasis | Tag::Strikethrough => {
                let range = self.without_space(range);
                let (style, mark) = match tag {
                    Tag::Strong => (Style::Strong, 2),
                    Tag::Emphasis => (Style::Emphasis, 1),
                    _ if self.text[range.clone()].starts_with("~~") => (Style::Strikethrough, 2),
                    _ => (Style::Strikethrough, 1),
                };
                let content = range.start + mark..range.end - mark;
                self.open_span(range, content, style);
            }
            Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            } => self.open_link(link_type, &dest_url, &title, range, "[", Style::Link),
            Tag::Image {
                link_type,
                dest_url,
                title,
                ..
            } => self.open_link(link_type, &dest_url, &title, range, "![", Style::Image),
            // The options do not enable the other tags.
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd, range: Range<usize>) {
        match tag {
            TagEnd::BlockQuote(_) | TagEnd::Item | TagEnd::FootnoteDefinition => {
                self.close_implicit_paragraph();
                let line_end = text::line_end(self.text, range.end);
                // Another container can start in the same line.
                let is_complete = text::is_blank(&self.text[range.end..line_end]);
                self.fill_to(if is_complete {
                    self.lines_end(range.end)
                } else {
                    text::line_start(self.text, range.end)
                });
                self.containers.pop();
            }
            TagEnd::List(_) => {
                self.lists.pop();
            }
            TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::CodeBlock
            | TagEnd::HtmlBlock
            | TagEnd::Table => self.finish_leaf(range.end),
            TagEnd::Strong
            | TagEnd::Emphasis
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image => {
                let text = self.text;
                if let Some(leaf) = &mut self.leaf
                    && let Some(index) = leaf.open_spans.pop()
                {
                    leaf.close_link(text, index);
                    leaf.inline_end = leaf.line_start + leaf.spans[index].range.end;
                }
            }
            _ => {}
        }
    }

    fn table(&mut self) -> Option<&mut Table> {
        match &mut self.leaf.as_mut()?.kind {
            BlockKind::Table(table) => Some(table),
            _ => None,
        }
    }

    /// Returns the end of the lines of a part that ends at `end`.
    fn lines_end(&self, end: usize) -> usize {
        if text::line_start(self.text, end) == end {
            end
        } else {
            text::after_break(self.text, text::line_end(self.text, end))
        }
    }

    fn open(&mut self, container: Container, start: usize) {
        self.close_implicit_paragraph();
        // The range of the parser can include empty lines, white space, and the marks
        // of the outer containers before the mark.
        let start = self.text.len() - self.text[start..].trim_ascii_start().len();
        let line = text::line_start(self.text, start);
        let outer = self.after_containers(&(line..text::line_end(self.text, start)));
        let start = start.max(outer + text::indentation(&self.text[outer..]));
        self.fill_to(line);
        let content_column = match &container {
            Container::Quote { .. } => 0,
            Container::Item(_) => {
                let line_end = text::line_end(self.text, start);
                item_mark(&self.text[line..line_end], start - line).content_column
            }
            Container::Footnote { .. } => column(&self.text[line..outer]) + DEEP_INDENTATION,
        };
        self.containers.push(Open {
            container,
            start,
            content_column,
        });
    }

    fn begin(&mut self, kind: BlockKind, start: usize) {
        self.close_implicit_paragraph();
        self.leaf = Some(self.new_leaf(kind, start));
    }

    fn new_leaf(&mut self, kind: BlockKind, start: usize) -> Leaf {
        let line_start = text::line_start(self.text, start).max(self.next_line);
        self.fill_to(line_start);
        Leaf {
            kind,
            line_start,
            start,
            inline_end: start,
            spans: Vec::new(),
            open_spans: Vec::new(),
        }
    }

    /// Returns the block for an inline part. The parser reports no paragraph for
    /// the text of a tight list.
    fn inline_leaf(&mut self, range: &Range<usize>) -> &mut Leaf {
        let leaf = self.leaf.take().unwrap_or_else(|| {
            // An escape starts before the text that the parser reports.
            let has_backslash = self.text[..range.start].ends_with('\\');
            let start = range.start - usize::from(has_backslash);
            self.new_leaf(BlockKind::Paragraph, start)
        });
        self.leaf.insert(leaf)
    }

    /// Returns the range of a span. At the end of a heading, the parser can include
    /// the white space after the span.
    fn without_space(&self, range: Range<usize>) -> Range<usize> {
        text::trimmed(self.text, range)
    }

    fn push_inline(&mut self, range: Range<usize>, content: Range<usize>, style: Style) {
        let leaf = self.inline_leaf(&range);
        leaf.inline_end = range.end;
        leaf.push_span(range, content, style);
    }

    /// Hides the backslashes that a table needs before the bars of a code span.
    fn escape_bars(&mut self, code: &Range<usize>) {
        if self.table().is_none() {
            return;
        }
        let bars = self.text[code.clone()].match_indices("\\|");
        if let Some(leaf) = &mut self.leaf {
            for (offset, bar) in bars {
                let start = code.start + offset;
                let end = start + bar.len();
                leaf.push_span(start..end, end - 1..end, Style::Escape);
            }
        }
    }

    fn open_span(&mut self, range: Range<usize>, content: Range<usize>, style: Style) {
        let leaf = self.inline_leaf(&range);
        leaf.inline_end = content.start;
        leaf.open_spans.push(leaf.spans.len());
        leaf.push_span(range, content, style);
    }

    fn open_link(
        &mut self,
        link_type: LinkType,
        target: &str,
        title: &str,
        mut range: Range<usize>,
        mark: &str,
        style: fn(Link) -> Style,
    ) {
        range = self.without_space(range);
        let kind = match link_type {
            LinkType::Inline => LinkKind::Inline,
            LinkType::Autolink | LinkType::Email => LinkKind::Automatic,
            LinkType::WikiLink { .. } => LinkKind::Wiki,
            _ => LinkKind::Reference,
        };
        // The parser reports `[label][]` without the empty brackets.
        if link_type == LinkType::Collapsed && self.text[range.end..].starts_with("[]") {
            range.end += "[]".len();
        }
        let (content, destination) = match kind {
            LinkKind::Wiki => {
                let has_bar = link_type == LinkType::WikiLink { has_pothole: true };
                let target = has_bar.then_some(target);
                let inner = inline::between(self.text, &range, &format!("{mark}["), "]]");
                let (content, destination) = inline::wiki_parts(self.text, inner, target);
                (content, Some(destination))
            }
            LinkKind::Automatic => {
                let content = inline::between(self.text, &range, "<", ">");
                (content.clone(), Some(content))
            }
            // The end of the text is known after the inner spans.
            LinkKind::Inline | LinkKind::Reference => {
                let start = inline::between(self.text, &range, mark, "").start;
                (start..start, None)
            }
        };
        let target = match (link_type, &destination) {
            (LinkType::Email, _) => format!("mailto:{target}"),
            (LinkType::WikiLink { .. }, Some(range)) => self.text[range.clone()].to_owned(),
            _ => target.to_owned(),
        };
        let leaf_start = self.inline_leaf(&range).line_start;
        let link = Link {
            kind,
            target,
            title: (!title.is_empty()).then(|| title.to_owned()),
            destination: destination.map(|range| range.start - leaf_start..range.end - leaf_start),
        };
        self.open_span(range, content, style(link));
    }

    fn close_implicit_paragraph(&mut self) {
        if let Some(leaf) = &self.leaf {
            self.finish_leaf(leaf.inline_end);
        }
    }

    fn finish_leaf(&mut self, end: usize) {
        let Some(mut leaf) = self.leaf.take() else {
            return;
        };
        let range = leaf.line_start..self.lines_end(end);
        if range.end <= self.next_line {
            return;
        }
        let first_mark = leaf.line_start..leaf.start;
        let mut marks = Vec::new();
        if !first_mark.is_empty() {
            marks.push(first_mark);
        }
        let source = &self.text[range.clone()];
        let lines = text::lines(source)
            .map(|line| range.start + line.start..range.start + line.end)
            .collect::<Vec<_>>();
        let is_code = matches!(leaf.kind, BlockKind::Code(_));
        let starts = lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                if index == 0 {
                    return leaf.start;
                }
                let start = self.after_containers(line);
                if is_code || leaf.kind == BlockKind::Html {
                    start
                } else {
                    start + text::indentation(&self.text[start..line.end])
                }
            })
            .collect::<Vec<_>>();
        for (line, start) in lines.iter().zip(&starts).skip(1) {
            if line.start < *start {
                marks.push(line.start..*start);
            }
        }
        if matches!(leaf.kind, BlockKind::Paragraph | BlockKind::Heading(_))
            && let ([_, .., last], Some(start)) = (lines.as_slice(), starts.last())
            && let Some(item) = unfinished_item(&self.text[*start..last.end])
        {
            marks.retain(|mark| mark.start < last.start);
            self.push_text(
                BlockKind::Paragraph,
                range.start..last.start,
                marks,
                leaf.spans,
            );
            self.open(Container::Item(item), *start);
            self.fill_to(range.end);
            self.containers.pop();
            return;
        }
        match &mut leaf.kind {
            BlockKind::Heading(_) => self.mark_heading(&leaf, &lines, &starts, &mut marks),
            BlockKind::CalloutTitle(title) => {
                if let Some(heading) = self.callout_at(leaf.start) {
                    let text = text::trimmed(self.text, heading.mark.end..range.end);
                    if !text.is_empty() {
                        marks.push(leaf.start..text.start);
                        title.text = text.start - range.start..text.end - range.start;
                    }
                }
            }
            BlockKind::Code(code) => {
                self.mark_code(code, leaf.line_start, &lines, &starts, &mut marks)
            }
            BlockKind::Table(_) => {
                if let (Some(line), Some(start)) = (lines.get(1), starts.get(1)) {
                    marks.push(*start..line.end);
                }
            }
            _ => {}
        }
        marks.sort_unstable_by_key(|mark| mark.start);

        self.push_text(leaf.kind, range, marks, leaf.spans);
    }

    /// Adds a block, and searches its text for URLs without marks.
    fn push_text(
        &mut self,
        kind: BlockKind,
        range: Range<usize>,
        marks: Vec<Range<usize>>,
        spans: Vec<Span>,
    ) {
        let mut spans = inline::nested(&self.text[range.clone()], spans);
        if matches!(
            kind,
            BlockKind::Paragraph
                | BlockKind::Heading(_)
                | BlockKind::Table(_)
                | BlockKind::CalloutTitle(_)
        ) {
            inline::add_automatic_links(&self.text[range.clone()], &mut spans);
        }
        self.push(kind, range, marks, spans);
    }

    fn mark_heading(
        &self,
        leaf: &Leaf,
        lines: &[Range<usize>],
        starts: &[usize],
        marks: &mut Vec<Range<usize>>,
    ) {
        let content = &self.text[leaf.start..];
        let (Some(last), Some(last_start)) = (lines.last(), starts.last()) else {
            return;
        };
        // A heading with an underline has two lines or more.
        if lines.len() == 1 {
            let level = content.bytes().take_while(|byte| *byte == b'#').count();
            let after = leaf.start + level;
            let opening_end = after + text::indentation(&self.text[after..last.end]);
            marks.push(leaf.start..opening_end);
            let closing = leaf.inline_end.max(opening_end)..last.end;
            if !closing.is_empty() {
                marks.push(closing);
            }
        } else {
            marks.push(*last_start..last.end);
        }
    }

    fn mark_code(
        &self,
        code: &mut Code,
        block_start: usize,
        lines: &[Range<usize>],
        starts: &[usize],
        marks: &mut Vec<Range<usize>>,
    ) {
        let mut code_lines = lines.iter().zip(starts).collect::<Vec<_>>();
        let mut indentation = DEEP_INDENTATION;
        if code.is_fenced {
            let (first, start) = code_lines.remove(0);
            let opening = &self.text[*start..first.end];
            marks.push(*start..first.end);
            // The code can have the same indentation as the fence.
            indentation = column(&self.text[first.start..*start])
                .saturating_sub(self.containers_column(first));
            if let Some((last, start)) = code_lines.last()
                && is_closing_fence(opening, &self.text[**start..last.end])
            {
                marks.push(**start..last.end);
                code_lines.pop();
            }
        }
        for (index, (line, start)) in code_lines.into_iter().enumerate() {
            // The mark of the first line already includes its indentation.
            let is_first = index == 0 && !code.is_fenced;
            let content = if is_first {
                *start
            } else {
                *start + leading_columns(&self.text[*start..line.end], indentation)
            };
            if *start < content {
                marks.push(*start..content);
            }
            code.lines
                .push(content - block_start..line.end - block_start);
        }
    }

    /// Returns the column where the content of the containers starts.
    fn containers_column(&self, line: &Range<usize>) -> usize {
        let start = self.after_containers(line);
        column(&self.text[line.start..start])
    }

    /// Returns the position after the marks of the containers in a line.
    fn after_containers(&self, line: &Range<usize>) -> usize {
        let mut position = line.start;
        for open in &self.containers {
            let rest = &self.text[position..line.end];
            if matches!(open.container, Container::Quote { .. }) {
                let indentation = text::indentation(rest);
                if indentation >= DEEP_INDENTATION || !rest[indentation..].starts_with('>') {
                    // The line continues a paragraph without the mark.
                    break;
                }
                position += indentation + 1;
                position += usize::from(self.text[position..line.end].starts_with([' ', '\t']));
            } else if (line.start..=line.end).contains(&open.start) {
                position = self.mark_end(&open.container, open.start);
            } else {
                let consumed = column(&self.text[line.start..position]);
                position += leading_columns(rest, open.content_column.saturating_sub(consumed));
                if column(&self.text[line.start..position]) < open.content_column {
                    // The line continues a paragraph without the indentation.
                    break;
                }
            }
        }
        position
    }

    /// Returns the end of the mark of a container that starts at `start`. The end is
    /// after the white space, and after the checkbox of a task.
    fn mark_end(&self, container: &Container, start: usize) -> usize {
        let line = text::line_start(self.text, start)..text::line_end(self.text, start);
        let after_space = |position: usize| {
            let position = position.min(line.end);
            position + text::indentation(&self.text[position..line.end])
        };
        match container {
            Container::Quote { .. } => start + ">".len(),
            Container::Item(item) => {
                let mark = item_mark(&self.text[line.clone()], start - line.start);
                let end = line.start + mark.end;
                if item.task.is_some() {
                    after_space(end + "[ ]".len())
                } else {
                    end
                }
            }
            Container::Footnote { .. } => {
                let mark = self.text[start..line.end].find("]:");
                after_space(mark.map_or(start, |index| start + index + "]:".len()))
            }
        }
    }

    /// Adds the lines up to `end` that the parser did not report.
    fn fill_to(&mut self, end: usize) {
        while self.next_line < end {
            let line = self.next_line..text::line_end(self.text, self.next_line);
            let mut range = line.start..text::after_break(self.text, line.end);
            let mut start = self.after_containers(&line);
            let content = &self.text[start..line.end];
            if !text::is_blank(content) {
                start += text::indentation(content);
            }
            let kind = if text::is_blank(content) {
                let starts_item = self.containers.iter().any(|open| {
                    line.contains(&open.start) && !matches!(open.container, Container::Quote { .. })
                });
                if starts_item {
                    BlockKind::Paragraph
                } else {
                    BlockKind::Blank
                }
            } else if let Some(title) = self.callout_title(&line) {
                BlockKind::CalloutTitle(title)
            } else {
                while self
                    .definitions
                    .next_if(|(definition, _)| definition.start < start)
                    .is_some()
                {}
                let known = self
                    .definitions
                    .next_if(|(definition, _)| definition.start < line.end);
                if let Some((definition, _)) = &known {
                    range.end = self.lines_end(definition.end).max(range.end);
                }
                let target = known.map(|(_, target)| target);
                inline::definition(&self.text[range.clone()], start - range.start, target)
                    .map_or(BlockKind::Paragraph, BlockKind::Definition)
            };
            let mark = line.start..start;
            let marks = if mark.is_empty() {
                Vec::new()
            } else {
                vec![mark]
            };
            self.push(kind, range, marks, Vec::new());
        }
    }

    /// Returns the title when the line starts a callout of GitHub without another text.
    fn callout_title(&self, line: &Range<usize>) -> Option<CalloutTitle> {
        let open = self.containers.last()?;
        match open.container {
            Container::Quote {
                callout: Some(callout),
            } if line.contains(&open.start) => Some(CalloutTitle {
                callout,
                name: callout::name(callout).to_owned(),
                text: 0..0,
            }),
            _ => None,
        }
    }

    /// Returns the first line of a callout whose name starts at a position.
    fn callout_at(&self, position: usize) -> Option<&Heading> {
        let index = self
            .callouts
            .binary_search_by_key(&position, |heading| heading.mark.start);
        Some(&self.callouts[index.ok()?])
    }

    /// Changes the quote that starts now to a callout if its first line has a name.
    fn set_callout(&mut self) {
        let Some(open) = self.containers.last() else {
            return;
        };
        let content = open.start + ">".len();
        let start = content + text::indentation(&self.text[content..]);
        let kind = self.callout_at(start).map(|heading| heading.callout);
        if let Some(Open {
            container: Container::Quote { callout },
            ..
        }) = self.containers.last_mut()
            && callout.is_none()
        {
            *callout = kind;
        }
    }

    /// Adds a block. The marks are positions in the text.
    fn push(
        &mut self,
        kind: BlockKind,
        range: Range<usize>,
        mut marks: Vec<Range<usize>>,
        spans: Vec<Span>,
    ) {
        for mark in &mut marks {
            *mark = mark.start - range.start..mark.end - range.start;
        }
        let containers = self
            .containers
            .iter()
            .map(|open| {
                let mut container = open.container.clone();
                if range.contains(&open.start) {
                    let end = self.mark_end(&container, open.start);
                    if let Container::Item(Item { marker, .. })
                    | Container::Footnote { marker, .. } = &mut container
                    {
                        *marker = Some(open.start - range.start..end - range.start);
                    }
                }
                container
            })
            .collect();
        self.next_line = range.end;
        self.blocks.push(Block {
            source: self.text[range].to_owned(),
            kind,
            containers,
            marks,
            spans,
        });
    }

    fn push_front_matter(&mut self, end: usize) {
        let lines = text::lines(&self.text[..end]).collect::<Vec<_>>();
        let marks = [lines.first(), lines.last()].into_iter().flatten().cloned();
        self.push(BlockKind::FrontMatter, 0..end, marks.collect(), Vec::new());
    }
}

impl Leaf {
    fn relative(&self, range: &Range<usize>) -> Range<usize> {
        range.start - self.line_start..range.end - self.line_start
    }

    fn push_span(&mut self, range: Range<usize>, content: Range<usize>, style: Style) {
        self.spans.push(Span {
            range: self.relative(&range),
            content: self.relative(&content),
            style,
        });
    }

    /// Completes the parts of a link that depend on its text.
    fn close_link(&mut self, text: &str, index: usize) {
        let base = self.line_start;
        let end = self.inline_end - base;
        let span = &mut self.spans[index];
        let (Style::Link(link) | Style::Image(link)) = &mut span.style else {
            return;
        };
        if matches!(link.kind, LinkKind::Inline | LinkKind::Reference) {
            span.content.end = end.clamp(span.content.start, span.range.end);
        }
        if link.kind == LinkKind::Inline {
            const SEPARATOR: &str = "](";
            let rest = base + span.content.end..base + span.range.end;
            // The parser can omit the text next to unusual brackets. It can also cut the
            // start of an image, and then the text has no separator.
            let Some(omitted) = text[rest.clone()].find(SEPARATOR) else {
                return;
            };
            span.content.end += omitted;
            let start = rest.start + omitted + SEPARATOR.len();
            let destination = inline::destination(text, start..rest.end);
            link.destination = Some(destination.start - base..destination.end - base);
        }
    }
}

/// The mark of a list item.
struct ItemMark {
    /// The position after the mark and the white space.
    end: usize,
    /// The column where the lines of the item start.
    content_column: usize,
}

/// Reads the mark of a list item at `start`.
fn item_mark(line: &str, start: usize) -> ItemMark {
    let digits = line.as_bytes()[start..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let sign_end = start + digits + 1;
    let end = sign_end + text::indentation(&line[sign_end..]);
    let next_column = column(&line[..sign_end]) + 1;
    let content_column = column(&line[..end]);
    if end == line.len() {
        ItemMark {
            end,
            content_column: next_column,
        }
    } else if content_column - next_column >= DEEP_INDENTATION {
        // So much white space starts a code block after one space.
        ItemMark {
            end: sign_end + 1,
            content_column: next_column,
        }
    } else {
        ItemMark {
            end,
            content_column,
        }
    }
}

/// Returns the item when the last line of a paragraph has only the mark of an item
/// and white space.
///
/// CommonMark reads `- ` below a text as the underline of a heading, and `1. ` as
/// text. The user is about to type the text of the item, so the lines above must not
/// change their form.
fn unfinished_item(line: &str) -> Option<Item> {
    let mark = line.trim_ascii_end();
    let number = match mark {
        "-" | "*" | "+" => None,
        // The first item of a list can follow a paragraph only with this number.
        "1." | "1)" => Some(1),
        _ => return None,
    };
    (mark.len() < line.len()).then_some(Item {
        number,
        is_first: true,
        task: None,
        marker: None,
    })
}

/// Returns the column after a text without line breaks.
fn column(text: &str) -> usize {
    text.chars().fold(0, |column, character| {
        if character == '\t' {
            (column / TAB_WIDTH + 1) * TAB_WIDTH
        } else {
            column + 1
        }
    })
}

/// Returns the length of the white space at the start, up to a number of columns.
fn leading_columns(text: &str, columns: usize) -> usize {
    (0..text::indentation(text))
        .find(|length| column(&text[..*length]) >= columns)
        .unwrap_or_else(|| text::indentation(text))
}

fn is_closing_fence(opening: &str, line: &str) -> bool {
    let Some(sign) = opening.chars().next() else {
        return false;
    };
    let length = |text: &str| text.chars().take_while(|found| *found == sign).count();
    let line = line.trim_ascii();
    line.chars().all(|found| found == sign) && length(line) >= length(opening)
}

const fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

const fn alignment(alignment: pulldown_cmark::Alignment) -> Alignment {
    match alignment {
        pulldown_cmark::Alignment::None => Alignment::None,
        pulldown_cmark::Alignment::Left => Alignment::Left,
        pulldown_cmark::Alignment::Center => Alignment::Center,
        pulldown_cmark::Alignment::Right => Alignment::Right,
    }
}

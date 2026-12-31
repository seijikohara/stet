//! The HTML of a document.

use std::{collections::HashMap, ops::Range};

use super::{HtmlExport, HtmlOptions, Images, checkbox, image, is_comment};
use crate::{
    highlight::{TokenKind, highlight},
    library::{Heading, Page},
    markdown::{
        Alignment, Block, BlockKind, Callout, Container, Link, LinkKind, Markdown, Style, Table,
    },
    script::is_japanese,
    statistics::Statistics,
    url::{self, encode},
    visible::{self, Piece},
};

const STYLE_SHEET: &str = include_str!("style.css");

/// Prevents scripts and requests. The styles and the images inside the page stay visible.
const OFFLINE_POLICY: &str = "<meta http-equiv=\"Content-Security-Policy\" \
     content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n";

/// The schemes that cannot start a program.
const SAFE_SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// A block, and its selected part.
type Selected<'a> = (&'a Block, Range<usize>);

/// The place of the result.
enum Target<'a> {
    Document {
        page: &'a Page,
        options: &'a HtmlOptions,
    },
    /// The clipboard. The reader does not have the files of the user.
    Fragment,
}

struct Writer<'a> {
    target: Target<'a>,
    html: String,
    /// The headings for each start in the text.
    anchors: HashMap<usize, &'a str>,
    /// The labels of the footnotes in the order of their first reference.
    footnotes: Vec<&'a str>,
    /// The number of footnotes with a reference in the result.
    referenced: usize,
    linked_images: Vec<String>,
}

pub(super) fn document(page: &Page, markdown: &Markdown, options: &HtmlOptions) -> HtmlExport {
    let range = 0..page.text.len();
    let blocks = visible::selected(markdown, &range).collect::<Vec<_>>();
    let anchors = page.headings.iter();
    let anchors = anchors.map(|heading| (heading.range.start, heading.anchor.as_str()));
    let mut writer = Writer::new(Target::Document { page, options }, &blocks);
    writer.anchors = anchors.collect();

    let statistics = Statistics::of(markdown, &range);
    // The language selects the forms of the kanji.
    let is_japanese = statistics.japanese_characters > statistics.words;
    let (language, contents) = if is_japanese {
        (" lang=\"ja\"", "目次")
    } else {
        ("", "Contents")
    };
    let policy = if options.is_offline {
        OFFLINE_POLICY
    } else {
        ""
    };
    writer.html = format!(
        "<!DOCTYPE html>\n<html{language}>\n<head>\n<meta charset=\"utf-8\">\n{policy}\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<style>\n{STYLE_SHEET}</style>\n</head>\n<body>\n",
        escaped(&page.title)
    );
    let headings = contents_headings(&page.headings);
    if !headings.is_empty() {
        writer.push(&format!(
            "<nav aria-label=\"{contents}\">\n<p>{contents}</p>\n"
        ));
        writer.push_contents(&headings);
        writer.push("</nav>\n");
    }
    writer.push("<main>\n");
    let mut start = 0;
    let starts = blocks.iter().map(|(block, _)| {
        let position = start;
        start += block.source.len();
        position
    });
    let starts = starts.collect::<Vec<_>>();
    writer.push_blocks(&blocks, &starts, 0);
    writer.push_footnotes(&blocks);
    writer.push("</main>\n</body>\n</html>\n");
    HtmlExport {
        html: writer.html,
        linked_images: writer.linked_images,
    }
}

pub(super) fn fragment(markdown: &Markdown, selection: &Range<usize>) -> String {
    let blocks = visible::selected(markdown, selection).collect::<Vec<_>>();
    let mut writer = Writer::new(Target::Fragment, &blocks);
    if let Some((block, range)) = inline_selection(&blocks) {
        writer.push_inline(block, range);
    } else {
        // A fragment has no anchors, so it does not need the positions.
        writer.push_blocks(&blocks, &vec![0; blocks.len()], 0);
        writer.push_footnotes(&blocks);
    }
    writer.html
}

/// Returns the selected text when it is a part of one paragraph, heading, or cell.
fn inline_selection<'a>(blocks: &[Selected<'a>]) -> Option<Selected<'a>> {
    let [(block, part)] = blocks else {
        return None;
    };
    let mut selected = block
        .text_ranges()
        .into_iter()
        .filter_map(|text| Some((visible::intersection(&text, part)?, text)));
    let (range, text) = selected.next()?;
    let is_part = range != text || matches!(block.kind, BlockKind::Table(_));
    (is_part && selected.next().is_none()).then_some((block, range))
}

/// Returns the headings for the table of contents. A single title at the start is not
/// a part of it.
fn contents_headings(headings: &[Heading]) -> Vec<&Heading> {
    let titles = headings.iter().filter(|heading| heading.level == 1).count();
    let has_title = titles == 1 && headings.first().is_some_and(|heading| heading.level == 1);
    let headings = headings.iter().skip(usize::from(has_title));
    headings
        .filter(|heading| !heading.text.is_empty())
        .collect()
}

impl<'a> Writer<'a> {
    fn new(target: Target<'a>, blocks: &[Selected<'a>]) -> Self {
        let mut footnotes = Vec::new();
        for (block, part) in blocks {
            for span in &block.spans {
                let label = &block.source[span.content.clone()];
                if span.style == Style::FootnoteReference
                    && visible::intersection(&span.content, part).is_some()
                    && !footnotes.contains(&label)
                {
                    footnotes.push(label);
                }
            }
        }
        Self {
            target,
            html: String::new(),
            anchors: HashMap::new(),
            footnotes,
            referenced: 0,
            linked_images: Vec::new(),
        }
    }

    fn push(&mut self, html: &str) {
        self.html.push_str(html);
    }

    fn is_document(&self) -> bool {
        matches!(self.target, Target::Document { .. })
    }

    fn allows_html(&self) -> bool {
        matches!(self.target, Target::Document { options, .. } if options.allows_html)
    }

    fn push_contents(&mut self, headings: &[&Heading]) {
        self.push("<ol>\n");
        let mut headings = headings;
        while let Some((first, rest)) = headings.split_first() {
            let count = rest
                .iter()
                .take_while(|heading| heading.level > first.level)
                .count();
            let (inner, others) = rest.split_at(count);
            let (anchor, text) = (escaped(&first.anchor), escaped(&first.text));
            self.push(&format!("<li><a href=\"#{anchor}\">{text}</a>"));
            if !inner.is_empty() {
                self.push("\n");
                self.push_contents(inner);
            }
            self.push("</li>\n");
            headings = others;
        }
        self.push("</ol>\n");
    }

    /// Writes blocks with the same `depth` containers around them. `starts` has the
    /// positions of the blocks in the text.
    fn push_blocks(&mut self, blocks: &[Selected<'a>], starts: &[usize], depth: usize) {
        let mut index = 0;
        while let Some((block, part)) = blocks.get(index) {
            let count = group_length(&blocks[index..], depth);
            let group = index..index + count;
            index = group.end;
            let (inner, inner_starts) = (&blocks[group.clone()], &starts[group.clone()]);
            match block.containers.get(depth) {
                None => self.push_block(block, part, starts[group.start]),
                Some(Container::Quote { callout }) => {
                    let class = callout.map(|callout| {
                        let name = callout_class(callout);
                        format!(" class=\"callout{name}\"")
                    });
                    let class = class.filter(|_| self.is_document()).unwrap_or_default();
                    self.push(&format!("<blockquote{class}>\n"));
                    self.push_blocks(inner, inner_starts, depth + 1);
                    self.push("</blockquote>\n");
                }
                Some(Container::Item(item)) => {
                    self.push_list(inner, inner_starts, depth, item.number);
                }
                // The footnotes are at the end.
                Some(Container::Footnote { .. }) => {}
            }
        }
    }

    fn push_list(
        &mut self,
        blocks: &[Selected<'a>],
        starts: &[usize],
        depth: usize,
        number: Option<u64>,
    ) {
        let content_end = blocks
            .iter()
            .rposition(|(block, _)| block.kind != BlockKind::Blank)
            .map_or(0, |last| last + 1);
        // An empty line between the parts of a list gives each part more space.
        let is_loose = blocks[..content_end].iter().any(|(block, _)| {
            block.kind == BlockKind::Blank && block.containers.len() <= depth + 1
        });
        let tag = if number.is_some() { "ol" } else { "ul" };
        let start = number.filter(|number| *number != 1);
        let start = start.map_or(String::new(), |number| format!(" start=\"{number}\""));
        self.push(&format!("<{tag}{start}>\n"));
        let mut index = 0;
        while index < content_end {
            let length = 1 + blocks[index + 1..content_end]
                .iter()
                .take_while(|(block, _)| !starts_item(block, depth))
                .count();
            let item = index..index + length;
            self.push_item(&blocks[item.clone()], &starts[item], depth, is_loose);
            index += length;
        }
        self.push(&format!("</{tag}>\n"));
    }

    fn push_item(
        &mut self,
        blocks: &[Selected<'a>],
        starts: &[usize],
        depth: usize,
        is_loose: bool,
    ) {
        let Some(((first, part), rest)) = blocks.split_first() else {
            return;
        };
        let task = match first.containers.get(depth) {
            Some(Container::Item(item)) => item.task,
            _ => None,
        };
        let is_document = self.is_document();
        self.push(match task {
            Some(_) if is_document => "<li class=\"task\">",
            _ => "<li>",
        });
        let is_text = first.kind == BlockKind::Paragraph && first.containers.len() == depth + 1;
        if is_text {
            self.push(if is_loose { "<p>" } else { "" });
            self.push(task.map_or("", checkbox));
            self.push_text(first, part);
            self.push(if is_loose { "</p>" } else { "" });
            if rest.iter().any(|(block, _)| block.kind != BlockKind::Blank) {
                self.push("\n");
                self.push_blocks(rest, &starts[1..], depth + 1);
            }
        } else {
            self.push(task.map_or("", checkbox));
            self.push_blocks(blocks, starts, depth + 1);
        }
        self.push("</li>\n");
    }

    fn push_block(&mut self, block: &'a Block, part: &Range<usize>, start: usize) {
        match &block.kind {
            BlockKind::Paragraph => {
                self.push("<p>");
                self.push_text(block, part);
                self.push("</p>\n");
            }
            BlockKind::Heading(level) => {
                let anchor = self.anchors.get(&start);
                let id = anchor.map_or(String::new(), |anchor| {
                    format!(" id=\"{}\"", escaped(anchor))
                });
                self.push(&format!("<h{level}{id}>"));
                self.push_text(block, part);
                self.push(&format!("</h{level}>\n"));
            }
            BlockKind::Code(_) => self.push_code(block, part),
            BlockKind::Table(table) => self.push_table(block, table, part),
            BlockKind::Html => {
                let pieces = visible::pieces(block, part.clone());
                let html = visible::text_without(&pieces, |_| false);
                if self.allows_html() {
                    self.push(&html);
                } else if !is_comment(&html) {
                    self.push(&format!("<pre>{}</pre>\n", escaped(html.trim_end())));
                }
            }
            BlockKind::Rule => self.push("<hr>\n"),
            BlockKind::CalloutTitle(title) => {
                self.push("<p><strong>");
                if title.text.is_empty() {
                    self.push(&escaped(&title.name));
                } else {
                    self.push_text(block, part);
                }
                self.push("</strong></p>\n");
            }
            BlockKind::FrontMatter | BlockKind::Definition(_) | BlockKind::Blank => {}
        }
    }

    fn push_text(&mut self, block: &'a Block, part: &Range<usize>) {
        for text in block.text_ranges() {
            if let Some(range) = visible::intersection(&text, part) {
                self.push_inline(block, range);
            }
        }
    }

    fn push_code(&mut self, block: &Block, part: &Range<usize>) {
        let BlockKind::Code(code) = &block.kind else {
            return;
        };
        self.push("<pre><code>");
        // The clipboard has no style sheet, so the classes have no meaning there.
        let tokens = if self.is_document() {
            highlight(block)
        } else {
            Vec::new()
        };
        let mut tokens = tokens.into_iter().peekable();
        for line in &code.lines {
            if line.end < part.start || part.end < line.start {
                continue;
            }
            let line = visible::intersection(line, part).unwrap_or(line.end..line.end);
            let mut position = line.start;
            while let Some(token) = tokens.next_if(|token| token.range.end <= line.end) {
                if token.range.start < position {
                    continue;
                }
                let class = token_class(token.kind);
                let before = escaped(&block.source[position..token.range.start]);
                let text = escaped(&block.source[token.range.clone()]);
                self.push(&format!("{before}<span class=\"{class}\">{text}</span>"));
                position = token.range.end;
            }
            self.push(&escaped(&block.source[position..line.end]));
            self.push("\n");
        }
        self.push("</code></pre>\n");
    }

    fn push_table(&mut self, block: &'a Block, table: &Table, part: &Range<usize>) {
        self.push("<table>\n");
        for (index, row) in table.rows.iter().enumerate() {
            let is_selected = row
                .iter()
                .any(|cell| cell.start < part.end && part.start < cell.end);
            if !is_selected && row.iter().any(|cell| !cell.is_empty()) {
                continue;
            }
            let tag = if index == 0 { "th" } else { "td" };
            self.push("<tr>");
            for (column, cell) in row.iter().enumerate() {
                let alignment = match table.alignments.get(column) {
                    None | Some(Alignment::None) => "",
                    Some(Alignment::Left) => " style=\"text-align: left\"",
                    Some(Alignment::Center) => " style=\"text-align: center\"",
                    Some(Alignment::Right) => " style=\"text-align: right\"",
                };
                self.push(&format!("<{tag}{alignment}>"));
                self.push_inline(block, cell.clone());
                self.push(&format!("</{tag}>"));
            }
            self.push("</tr>\n");
        }
        self.push("</table>\n");
    }

    fn push_footnotes(&mut self, blocks: &[Selected<'a>]) {
        let labels = self.footnotes.clone();
        // For each footnote, the depth of its container and its blocks.
        let definitions = labels.into_iter().enumerate().filter_map(|(index, label)| {
            let depth = |block: &Block| {
                block.containers.iter().position(|container| {
                    matches!(container, Container::Footnote { label: found, .. } if found == label)
                })
            };
            let first = blocks
                .iter()
                .position(|(block, _)| depth(block).is_some())?;
            let count = blocks[first..]
                .iter()
                .take_while(|(block, _)| depth(block).is_some())
                .count();
            Some((index + 1, depth(blocks[first].0)?, first..first + count))
        });
        let definitions = definitions.collect::<Vec<_>>();
        if definitions.is_empty() {
            return;
        }
        self.push("<hr>\n<ol>\n");
        for (number, depth, range) in definitions {
            let id = if self.is_document() {
                format!(" id=\"fn-{number}\"")
            } else {
                String::new()
            };
            self.push(&format!("<li value=\"{number}\"{id}>\n"));
            let inner = &blocks[range];
            // The headings of a footnote have no anchors.
            self.push_blocks(inner, &vec![usize::MAX; inner.len()], depth + 1);
            if self.is_document() {
                self.push(&format!("<a href=\"#fnref-{number}\">↩</a>"));
            }
            self.push("</li>\n");
        }
        self.push("</ol>\n");
    }

    fn push_inline(&mut self, block: &'a Block, range: Range<usize>) {
        let pieces = visible::pieces(block, range);
        // The closing tags of the open formats.
        let mut closing = Vec::<&str>::new();
        // The alternative text of an image, and the depth of the image.
        let mut alternative = None::<(String, usize)>;
        let mut is_in_html = false;
        for (index, piece) in pieces.iter().enumerate() {
            match piece {
                Piece::Open(span) => {
                    if let (Style::Image(_), None) = (&span.style, &alternative) {
                        alternative = Some((String::new(), closing.len()));
                    }
                    let is_visible = alternative.is_none();
                    let (opening, end) = match &span.style {
                        _ if !is_visible => (String::new(), ""),
                        Style::Strong => ("<strong>".to_owned(), "</strong>"),
                        Style::Emphasis => ("<em>".to_owned(), "</em>"),
                        Style::Strikethrough => ("<del>".to_owned(), "</del>"),
                        Style::Code => ("<code>".to_owned(), "</code>"),
                        Style::HardBreak => ("<br>".to_owned(), ""),
                        Style::Link(link) => self.link_tags(link),
                        Style::FootnoteReference => {
                            self.footnote_tags(&block.source[span.content.clone()])
                        }
                        Style::Html => {
                            is_in_html = true;
                            (String::new(), "")
                        }
                        Style::Image(_) | Style::Escape | Style::Entity(_) => (String::new(), ""),
                    };
                    self.push(&opening);
                    closing.push(end);
                }
                Piece::Close(span) => {
                    let end = closing.pop().unwrap_or_default();
                    self.push(end);
                    is_in_html = false;
                    let is_end = |(_, depth): &mut (String, usize)| *depth == closing.len();
                    if let (Style::Image(link), Some((text, _))) =
                        (&span.style, alternative.take_if(is_end))
                    {
                        self.push_image(link, &text);
                    }
                }
                Piece::Text(text) => {
                    if let Some((alternative, _)) = &mut alternative {
                        alternative.push_str(text);
                    } else if is_in_html && self.allows_html() {
                        self.push(text);
                    } else if is_in_html {
                        if !is_comment(text) {
                            self.push(&escaped(text));
                        }
                    } else {
                        let is_reference = matches!(
                            index.checked_sub(1).map(|before| &pieces[before]),
                            Some(Piece::Open(span)) if span.style == Style::FootnoteReference
                        );
                        // The number of the footnote replaces its label.
                        if !is_reference {
                            let next = pieces[index + 1..].iter().find_map(first_character);
                            self.push_lines(text, next);
                        }
                    }
                }
            }
        }
    }

    /// Writes text. A line break between two Japanese characters disappears, because
    /// browsers would show a space.
    fn push_lines(&mut self, text: &str, next: Option<char>) {
        let mut lines = text
            .split('\n')
            .map(|line| line.trim_end_matches('\r'))
            .peekable();
        while let Some(line) = lines.next() {
            self.push(&escaped(line));
            let Some(following) = lines.peek() else {
                break;
            };
            let before = self.html.chars().next_back();
            let after = following.chars().next().or(next);
            let is_joined = [before, after]
                .into_iter()
                .all(|character| character.is_some_and(is_wide));
            if !is_joined {
                self.push("\n");
            }
        }
    }

    fn link_tags(&self, link: &Link) -> (String, &'static str) {
        let target = match (&self.target, link.kind) {
            (Target::Document { page, .. }, LinkKind::Wiki) => link
                .target
                .strip_prefix('#')
                .and_then(|heading| page.position_of(heading))
                .and_then(|start| self.anchors.get(&start))
                .map(|anchor| format!("#{anchor}")),
            (Target::Document { .. }, _) => safe_url(&link.target),
            (Target::Fragment, _) => {
                safe_url(&link.target).filter(|target| url::is_external(target))
            }
        };
        let Some(target) = target else {
            return (String::new(), "");
        };
        (
            format!("<a href=\"{}\"{}>", escaped(&target), title(link)),
            "</a>",
        )
    }

    fn footnote_tags(&mut self, label: &str) -> (String, &'static str) {
        let number = self.footnotes.iter().position(|known| *known == label);
        let number = number.map_or(0, |index| index + 1);
        if !self.is_document() {
            return (format!("<sup>{number}"), "</sup>");
        }
        // Only the first reference is the target of the link in the footnote.
        let id = if number > self.referenced {
            self.referenced = number;
            format!(" id=\"fnref-{number}\"")
        } else {
            String::new()
        };
        (
            format!("<sup{id}><a href=\"#fn-{number}\">{number}</a>"),
            "</sup>",
        )
    }

    fn push_image(&mut self, link: &Link, alternative: &str) {
        let source = match &self.target {
            Target::Document { options, .. } => match &options.images {
                Images::Linked => safe_url(&link.target),
                Images::Embedded { folder } => {
                    image::data_url(folder, &link.target).or_else(|| {
                        self.linked_images.push(link.target.clone());
                        safe_url(&link.target)
                    })
                }
            },
            Target::Fragment => safe_url(&link.target).filter(|url| url::is_external(url)),
        };
        let alternative = escaped(alternative);
        self.push(&source.map_or(alternative.clone(), |source| {
            let (source, title) = (escaped(&source), title(link));
            format!("<img src=\"{source}\" alt=\"{alternative}\"{title}>")
        }));
    }
}

/// Returns the class for the color of a callout.
const fn callout_class(callout: Callout) -> &'static str {
    match callout {
        Callout::Note => " note",
        Callout::Tip => " tip",
        Callout::Important => " important",
        Callout::Warning => " warning",
        Callout::Caution => " caution",
        Callout::Other => "",
    }
}

/// Returns the number of blocks that belong to the same container at `depth`.
fn group_length(blocks: &[Selected<'_>], depth: usize) -> usize {
    let Some(((first, _), rest)) = blocks.split_first() else {
        return 0;
    };
    let Some(container) = first.containers.get(depth) else {
        return 1;
    };
    let continues = |block: &Block| match (container, block.containers.get(depth)) {
        (Container::Quote { callout: first }, Some(Container::Quote { callout })) => {
            let is_title = matches!(block.kind, BlockKind::CalloutTitle(_));
            first == callout && !(is_title && block.containers.len() == depth + 1)
        }
        (Container::Item(first), Some(Container::Item(item))) => {
            let starts_list = item.is_first && item.marker.is_some();
            !starts_list && first.number.is_some() == item.number.is_some()
        }
        (Container::Footnote { label: first, .. }, Some(Container::Footnote { label, marker })) => {
            first == label && marker.is_none()
        }
        _ => false,
    };
    let is_list = matches!(container, Container::Item(_));
    let mut length = 1;
    for (index, (block, _)) in rest.iter().enumerate() {
        if continues(block) {
            length = index + 2;
        } else if !(is_list && block.kind == BlockKind::Blank && block.containers.len() == depth) {
            // An empty line between two items is not inside the list.
            break;
        }
    }
    length
}

fn starts_item(block: &Block, depth: usize) -> bool {
    matches!(
        block.containers.get(depth),
        Some(Container::Item(item)) if item.marker.is_some()
    )
}

fn first_character(piece: &Piece<'_>) -> Option<char> {
    match piece {
        Piece::Text(text) => text.chars().next(),
        _ => None,
    }
}

/// Returns whether the character is a part of Japanese text, with its punctuation.
fn is_wide(character: char) -> bool {
    is_japanese(character)
        || matches!(character, '\u{3001}'..='\u{303F}' | '・' | '\u{FF01}'..='\u{FF60}')
}

/// Returns the URL, or `None` when it can start a program.
pub fn safe_url(target: &str) -> Option<String> {
    // Browsers ignore white space at the start, and line breaks everywhere.
    let target = target.trim();
    let is_safe = !target.contains(char::is_control)
        && url::scheme(target).is_none_or(|scheme| {
            SAFE_SCHEMES
                .iter()
                .any(|safe| scheme.eq_ignore_ascii_case(safe))
        });
    is_safe.then(|| encode(target, char::is_whitespace))
}

fn title(link: &Link) -> String {
    link.title.as_ref().map_or(String::new(), |title| {
        format!(" title=\"{}\"", escaped(title))
    })
}

/// Returns text that HTML shows as it is. The result is also safe in an attribute.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const fn token_class(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Comment => "comment",
        TokenKind::String => "string",
        TokenKind::Number => "number",
        TokenKind::Keyword => "keyword",
        TokenKind::Type => "type",
        TokenKind::Function => "function",
        TokenKind::Property => "property",
        TokenKind::Variable => "variable",
        TokenKind::Annotation => "annotation",
        TokenKind::Tag => "tag",
        TokenKind::Inserted => "inserted",
        TokenKind::Deleted => "deleted",
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;
    use crate::testing::Random;

    fn export(text: &str, options: &HtmlOptions) -> HtmlExport {
        let markdown = Markdown::parse(text);
        let page = Page::new(Path::new("name.md"), text, &markdown);
        document(&page, &markdown, options)
    }

    /// Returns the content of the element `main`.
    fn main_of(text: &str) -> String {
        let html = export(text, &HtmlOptions::default()).html;
        let (_, main) = html.split_once("<main>\n").unwrap();
        main.split_once("</main>").unwrap().0.to_owned()
    }

    fn fragment_of(text: &str) -> String {
        fragment(&Markdown::parse(text), &(0..text.len()))
    }

    #[test]
    fn writes_the_blocks() {
        for (text, expected) in [
            ("a\nb\n\nc", "<p>a\nb</p>\n<p>c</p>\n"),
            ("## A & b\n", "<h2 id=\"a--b\">A &amp; b</h2>\n"),
            ("***\n", "<hr>\n"),
            (
                "```\n<a>\n\nb\n```\n",
                "<pre><code>&lt;a&gt;\n\nb\n</code></pre>\n",
            ),
            (
                "```rust\nlet a = 1;\n```\n",
                "<pre><code><span class=\"keyword\">let</span> a = \
                 <span class=\"number\">1</span>;\n</code></pre>\n",
            ),
            (
                "| a | b |\n|--:|---|\n| *1* | |\n",
                "<table>\n<tr><th style=\"text-align: right\">a</th><th>b</th></tr>\n\
                 <tr><td style=\"text-align: right\"><em>1</em></td><td></td></tr>\n</table>\n",
            ),
            (
                ">\n> [!NOTE]\n> a\n",
                "<blockquote>\n<p>[!NOTE]\na</p>\n</blockquote>\n",
            ),
            (
                "> [!NOTE]\n> a\n",
                "<blockquote class=\"callout note\">\n<p><strong>Note</strong></p>\n\
                 <p>a</p>\n</blockquote>\n",
            ),
            (
                "> [!info]-\n> a\n",
                "<blockquote class=\"callout\">\n<p><strong>Info</strong></p>\n\
                 <p>a</p>\n</blockquote>\n",
            ),
            (
                "> [!NOTE]+ The *title*\n> a\n",
                "<blockquote class=\"callout note\">\n\
                 <p><strong>The <em>title</em></strong></p>\n<p>a</p>\n</blockquote>\n",
            ),
            (
                "> a\n\n> b\n",
                "<blockquote>\n<p>a</p>\n</blockquote>\n<blockquote>\n<p>b</p>\n</blockquote>\n",
            ),
            ("---\na: b\n---\n\n[x]: y\n", ""),
        ] {
            assert_eq!(main_of(text), expected, "{text}");
        }
    }

    #[test]
    fn writes_the_lists() {
        for (text, expected) in [
            (
                "- a\n  - b\n  - c\n- d\n",
                "<ul>\n<li>a\n<ul>\n<li>b</li>\n<li>c</li>\n</ul>\n</li>\n<li>d</li>\n</ul>\n",
            ),
            (
                "3. a\n\n4. b\n\n   c\n\ntext\n",
                "<ol start=\"3\">\n<li><p>a</p></li>\n<li><p>b</p>\n<p>c</p>\n</li>\n</ol>\n\
                 <p>text</p>\n",
            ),
            (
                "- [x] a\n- [ ] b\n",
                "<ul>\n<li class=\"task\">☑ a</li>\n<li class=\"task\">☐ b</li>\n</ul>\n",
            ),
            (
                "- a\n\n1. b\n",
                "<ul>\n<li>a</li>\n</ul>\n<ol>\n<li>b</li>\n</ol>\n",
            ),
            (
                "- a\n* b\n",
                "<ul>\n<li>a</li>\n</ul>\n<ul>\n<li>b</li>\n</ul>\n",
            ),
            (
                "- ```\n  a\n  ```\n",
                "<ul>\n<li><pre><code>a\n</code></pre>\n</li>\n</ul>\n",
            ),
        ] {
            assert_eq!(main_of(text), expected, "{text}");
        }
    }

    #[test]
    fn writes_the_formats() {
        for (text, expected) in [
            (
                "**a *b*** ~~c~~ `<d>`",
                "<strong>a <em>b</em></strong> <del>c</del> <code>&lt;d&gt;</code>",
            ),
            ("a  \nb\\\nc", "a<br>\nb<br>\nc"),
            ("&lt; &amp;amp; \\<", "&lt; &amp;amp; &lt;"),
            ("[a](b c.md)", "[a](b c.md)"),
            (
                "[a](<b c.md> \"t\\\"\")",
                "<a href=\"b%20c.md\" title=\"t&quot;\">a</a>",
            ),
            ("[a][b]\n\n[b]: c.md", "<a href=\"c.md\">a</a>"),
            (
                "www.a.example",
                "<a href=\"http://www.a.example\">www.a.example</a>",
            ),
            (
                "[![*a* b](c.png)](d)",
                "<a href=\"d\"><img src=\"c.png\" alt=\"a b\"></a>",
            ),
            (
                "[[page|text]] ![[x.png]]",
                "text <img src=\"x.png\" alt=\"x.png\">",
            ),
            ("日本語の\n段落。\nRust\nです", "日本語の段落。\nRust\nです"),
            ("> 日本語\n> **です**", "日本語<strong>です</strong>"),
        ] {
            let html = main_of(text);
            assert!(
                html.contains(&format!("<p>{expected}</p>")),
                "{text}\n{html}"
            );
        }
        assert!(main_of("## A b\n\n[[#a B]]").contains("<a href=\"#a-b\">#a B</a>"));
    }

    #[test]
    fn shows_html_as_text_unless_the_user_allows_it() {
        let text = "a <b onclick=\"x\">c</b><!-- d -->\n\n<script>e</script>\n\n<!-- f -->\n";
        let html = main_of(text);
        assert_eq!(
            html,
            "<p>a &lt;b onclick=&quot;x&quot;&gt;c&lt;/b&gt;</p>\n\
             <pre>&lt;script&gt;e&lt;/script&gt;</pre>\n"
        );
        let options = HtmlOptions {
            allows_html: true,
            ..HtmlOptions::default()
        };
        let html = export(text, &options).html;
        assert!(html.contains("<b onclick=\"x\">c</b><!-- d -->"));
        assert!(html.contains("<script>e</script>\n"));
        // The clipboard never contains the tags.
        assert!(!fragment_of(text).contains("<script"));
    }

    #[test]
    fn removes_the_urls_that_can_start_a_program() {
        for target in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "<java&#10;script:alert(1)>",
            "< javascript:alert(1)>",
            "&#1;javascript:alert(1)",
            "javascript&colon;alert(1)",
            "data:text/html,x",
            "vbscript:x",
            "file:///etc/passwd",
        ] {
            for text in [format!("[a]({target})"), format!("![a]({target})")] {
                for html in [main_of(&text), fragment_of(&text)] {
                    let has_url = html.contains("href=") || html.contains("src=");
                    assert!(!has_url && html.contains('a'), "{text}\n{html}");
                }
            }
        }
        assert!(main_of("[a](HTTPS://a.example)").contains("href=\"HTTPS://a.example\""));
    }

    #[test]
    fn moves_the_footnotes_to_the_end() {
        let html =
            main_of("[^b]: B\n\na[^a] b[^b] c[^a]\n\n[^a]: A *x*\n\n    y\n\n[^c]: unused\n");
        assert_eq!(
            html,
            "<p>a<sup id=\"fnref-1\"><a href=\"#fn-1\">1</a></sup> \
             b<sup id=\"fnref-2\"><a href=\"#fn-2\">2</a></sup> \
             c<sup><a href=\"#fn-1\">1</a></sup></p>\n<hr>\n<ol>\n\
             <li value=\"1\" id=\"fn-1\">\n<p>A <em>x</em></p>\n<p>y</p>\n\
             <a href=\"#fnref-1\">↩</a></li>\n\
             <li value=\"2\" id=\"fn-2\">\n<p>B</p>\n<a href=\"#fnref-2\">↩</a></li>\n</ol>\n"
        );
    }

    #[test]
    fn has_a_table_of_contents() {
        let html = export(
            "# T <x>\n\n## A\n\n#### B\n\n### C\n\n## A\n",
            &HtmlOptions::default(),
        );
        let (_, nav) = html.html.split_once("<p>Contents</p>\n").unwrap();
        let nav = nav.split_once("</nav>").unwrap().0.replace('\n', "");
        assert_eq!(
            nav,
            "<ol><li><a href=\"#a\">A</a><ol><li><a href=\"#b\">B</a></li>\
             <li><a href=\"#c\">C</a></li></ol></li><li><a href=\"#a-1\">A</a></li></ol>"
        );
        assert!(html.html.contains("<title>T</title>"));
        let html = export("# 題名\n\n日本語の文章\n\n## 節", &HtmlOptions::default()).html;
        assert!(html.contains("<html lang=\"ja\">") && html.contains("<p>目次</p>"));
        assert!(
            !export("text", &HtmlOptions::default())
                .html
                .contains("<nav")
        );
    }

    #[test]
    fn embeds_the_images() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a b.png"), [0, 1, 2]).unwrap();
        fs::write(folder.path().join("secret.txt"), "x").unwrap();
        let text = "![a](a%20b.png) ![b](gone.png) ![c](https://a.example/c.png) ![d](secret.txt)";
        let options = HtmlOptions {
            images: Images::Embedded {
                folder: folder.path().to_owned(),
            },
            ..HtmlOptions::default()
        };
        let export = export(text, &options);
        assert!(
            export
                .html
                .contains("<img src=\"data:image/png;base64,AAEC\" alt=\"a\">")
        );
        assert_eq!(
            export.linked_images,
            ["gone.png", "https://a.example/c.png", "secret.txt"]
        );
    }

    #[test]
    fn an_offline_page_prevents_requests() {
        const POLICY: &str = "default-src 'none'; img-src data:";
        let offline = HtmlOptions {
            is_offline: true,
            ..HtmlOptions::default()
        };
        let html = export("![a](https://a.example/a.png)", &offline).html;
        // A later policy would not apply to the parts before it.
        let (head, _) = html.split_once("<title>").unwrap();
        assert!(head.contains(POLICY));
        let html = export("a", &HtmlOptions::default()).html;
        assert!(!html.contains(POLICY));
    }

    #[test]
    fn copies_a_selection() {
        let text = "# One two\n\n- a **b**\n- c\n\n[d](e.md) [f](https://f.example) ![g](g.png)\n";
        let markdown = Markdown::parse(text);
        let selected = |part: &str| {
            let start = text.find(part).unwrap();
            fragment(&markdown, &(start..start + part.len()))
        };
        assert_eq!(selected("two"), "two");
        assert_eq!(selected("One two"), "<h1>One two</h1>\n");
        assert_eq!(selected("a **b"), "a <strong>b</strong>");
        assert_eq!(
            selected("b**\n- c"),
            "<ul>\n<li><strong>b</strong></li>\n<li>c</li>\n</ul>\n"
        );
        // The reader does not have the files of the user.
        assert_eq!(
            selected("[d](e.md) [f](https://f.example) ![g](g.png)"),
            "<p>d <a href=\"https://f.example\">f</a> g</p>\n"
        );
        assert_eq!(fragment(&markdown, &(3..3)), "");
    }

    #[test]
    fn the_tags_of_every_document_match() {
        let mut random = Random::new();
        for _ in 0..3000 {
            let text = random.text();
            let whole = main_of(&text);
            let (first, second) = (random.below(text.len()), random.below(text.len()));
            let start = text.floor_char_boundary(first.min(second));
            let end = text.ceil_char_boundary(first.max(second));
            let selection = fragment(&Markdown::parse(&text), &(start..end));
            let html = whole + &selection;
            let mut open = Vec::new();
            let tags = html.split('<').skip(1).map(|tag| {
                let end = tag.find('>').unwrap_or_else(|| panic!("{text:?}\n{html}"));
                &tag[..end]
            });
            for tag in tags {
                let name = tag.split(' ').next().unwrap_or_default();
                if let Some(name) = name.strip_prefix('/') {
                    assert_eq!(open.pop(), Some(name), "{text:?}\n{html}");
                } else if !["br", "hr", "img"].contains(&name) {
                    open.push(name);
                }
            }
            assert_eq!(open, [""; 0], "{text:?}\n{html}");
        }
    }
}

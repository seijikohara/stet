//! The parts of a Markdown file that the index contains.

use std::{collections::HashMap, ops::Range, path::Path, sync::LazyLock};

use memchr::memchr_iter;
use regex::Regex;
use unicode_normalization::UnicodeNormalization as _;

use super::{front_matter, html};
use crate::{
    markdown::{Block, BlockKind, Link, LinkKind, Markdown, Style},
    visible,
};

/// The extension of the files with JSX. Their `import` lines are not text.
const JSX_EXTENSION: &str = "mdx";

/// Characters that can be directly before a tag, apart from white space.
const BEFORE_TAG: &str = "([{\"'*_~、。（「『【";

/// The index of one Markdown text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// The text without the byte order mark. All ranges refer to it.
    pub text: String,
    /// The title in the front matter, the first heading, or the name of the file.
    pub title: String,
    /// The headings.
    pub headings: Vec<Heading>,
    /// The links, the images, and the definitions of reference links.
    pub links: Vec<PageLink>,
    /// The targets of `<a href>` and `<img src>`, in the order of the text. Only a rename
    /// uses them.
    pub html_links: Vec<PageLink>,
    /// The tags in the front matter and in the text.
    pub tags: Vec<Tag>,
    /// The names that HTML elements define, such as `<a id="name">`.
    names: Vec<String>,
}

/// A heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// The level from 1 to 6.
    pub level: u8,
    /// The text without the marks.
    pub text: String,
    /// The name that GitHub gives the heading. A link refers to it after `#`.
    pub anchor: String,
    /// The lines of the heading in the text.
    pub range: Range<usize>,
}

/// The place where a page defines the target of a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLink {
    /// The notation. [`LinkKind::Reference`] is the line `[label]: target`, and the
    /// links that use the label are not in the index.
    pub kind: LinkKind,
    /// Whether the link is an attribute of an HTML element.
    pub is_html: bool,
    /// Whether the link shows an image.
    pub is_image: bool,
    /// The target without escapes.
    pub target: String,
    /// The bytes of the link in the text of the page.
    pub range: Range<usize>,
    /// The bytes of the target.
    pub destination: Range<usize>,
}

/// A tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// The name without the `#`. A slash separates the levels.
    pub name: String,
    /// The bytes of the name in the text.
    pub range: Range<usize>,
}

impl Page {
    /// Reads the parts of a text. `path` supplies the title when the text has none.
    ///
    /// Call the function also for text that the user did not save yet.
    pub fn new(path: &Path, text: &str, markdown: &Markdown) -> Self {
        let is_jsx = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(JSX_EXTENSION));
        let mut page = Self {
            text: text.to_owned(),
            title: String::new(),
            headings: headings(markdown),
            links: Vec::new(),
            html_links: Vec::new(),
            tags: Vec::new(),
            names: Vec::new(),
        };
        let mut title = None;
        for (index, block) in markdown.blocks().iter().enumerate() {
            let start = markdown.range(index).start;
            match &block.kind {
                BlockKind::FrontMatter => {
                    let front_matter = front_matter::read(&block.source);
                    title = front_matter.title;
                    page.tags = front_matter.tags;
                }
                BlockKind::Paragraph if is_jsx && is_module_line(&block.source) => {}
                BlockKind::Paragraph
                | BlockKind::Heading(_)
                | BlockKind::Table(_)
                | BlockKind::CalloutTitle(_) => {
                    page.add_spans(block, start);
                    page.add_tags(block, start);
                }
                BlockKind::Html => page.add_html(&block.source, start),
                BlockKind::Definition(definition) => {
                    let destination = in_text(&definition.destination, start);
                    page.links.push(PageLink {
                        kind: LinkKind::Reference,
                        is_html: false,
                        is_image: false,
                        target: definition.target.clone(),
                        range: in_text(&(0..block.source.trim_ascii_end().len()), start),
                        destination,
                    });
                }
                _ => {}
            }
        }
        page.title = title
            .or_else(|| {
                let mut headings = page.headings.iter();
                headings
                    .find(|heading| !heading.text.is_empty())
                    .map(|heading| heading.text.clone())
            })
            .unwrap_or_else(|| file_stem(path));
        page
    }

    /// Returns the position of the part that `#anchor` refers to. The anchor has no
    /// escapes.
    ///
    /// The function also accepts the text of a heading, because `[[page#A heading]]`
    /// uses it.
    pub fn position_of(&self, anchor: &str) -> Option<usize> {
        let anchor = anchor.nfc().collect::<String>();
        let slug = slug(&anchor);
        let position = |matches: &dyn Fn(&Heading) -> bool| {
            let mut headings = self.headings.iter();
            headings
                .find(|heading| matches(heading))
                .map(|heading| heading.range.start)
        };
        position(&|heading| heading.anchor == anchor)
            .or_else(|| self.name_position(&anchor))
            .or_else(|| position(&|heading| heading.anchor == slug))
    }

    /// Returns whether GitHub finds the anchor.
    pub(super) fn has_anchor(&self, anchor: &str) -> bool {
        let anchor = anchor.nfc().collect::<String>();
        self.headings.iter().any(|heading| heading.anchor == anchor) || self.names.contains(&anchor)
    }

    fn name_position(&self, name: &str) -> Option<usize> {
        let is_known = self.names.iter().any(|known| known == name);
        is_known
            .then(|| {
                let mut found = NAME.captures_iter(&self.text);
                found.find_map(|captures| {
                    captures
                        .get(1)
                        .filter(|found| found.as_str() == name)
                        .map(|found| found.start())
                })
            })
            .flatten()
    }

    fn add_spans(&mut self, block: &Block, start: usize) {
        for span in &block.spans {
            let (link, is_image) = match &span.style {
                Style::Link(link) => (link, false),
                Style::Image(link) => (link, true),
                Style::Html => {
                    self.add_html(&block.source[span.range.clone()], span.range.start + start);
                    continue;
                }
                _ => continue,
            };
            // The definition contains the target of a reference link.
            let Link {
                kind,
                target,
                destination: Some(destination),
                ..
            } = link
            else {
                continue;
            };
            self.links.push(PageLink {
                kind: *kind,
                is_html: false,
                is_image,
                target: target.clone(),
                range: in_text(&span.range, start),
                destination: in_text(destination, start),
            });
        }
    }

    /// Adds the names and the links of an HTML text. `start` is its position in the page.
    fn add_html(&mut self, html: &str, start: usize) {
        self.html_links
            .extend(html::links(html).map(|link| PageLink {
                kind: LinkKind::Inline,
                is_html: true,
                is_image: link.is_image,
                target: link.target,
                range: in_text(&link.range, start),
                destination: in_text(&link.destination, start),
            }));
        let names = NAME.captures_iter(html).filter_map(|captures| {
            let name = captures.get(1)?.as_str();
            Some(name.nfc().collect::<String>())
        });
        self.names.extend(names);
    }

    fn add_tags(&mut self, block: &Block, start: usize) {
        for part in block.text_ranges() {
            for offset in memchr_iter(b'#', block.source[part.clone()].as_bytes()) {
                let sign = part.start + offset;
                let is_separate = block.source[part.start..sign]
                    .chars()
                    .next_back()
                    .is_none_or(|before| before.is_whitespace() || BEFORE_TAG.contains(before));
                let is_text = || {
                    block.spans.iter().all(|span| {
                        let is_format = matches!(
                            span.style,
                            Style::Strong | Style::Emphasis | Style::Strikethrough
                        );
                        is_format || !span.range.contains(&sign)
                    })
                };
                if is_separate
                    && let Some(name) = tag_name(&block.source[sign + 1..part.end])
                    && is_text()
                {
                    let range = sign + 1..sign + 1 + name.len();
                    self.tags.push(Tag {
                        name: name.to_owned(),
                        range: in_text(&range, start),
                    });
                }
            }
        }
    }
}

/// The attributes that define the target of a link.
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<[a-z][^<>]*?\s(?:id|name)\s*=\s*["']?([^"'\s<>]+)"#)
        .expect("the expression is valid")
});

/// The characters that GitHub removes from the text of a heading.
static REMOVED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[^\p{Alphabetic}\p{M}\p{Nd}\p{Pc}\- ]").expect("the expression is valid")
});

/// Returns the headings of a document, for the outline.
pub fn headings(markdown: &Markdown) -> Vec<Heading> {
    // The number of the headings with the same text before.
    let mut counts = HashMap::<String, usize>::new();
    let headings = markdown.blocks().iter().enumerate();
    headings
        .filter_map(|(index, block)| {
            let BlockKind::Heading(level) = block.kind else {
                return None;
            };
            let pieces = block
                .text_ranges()
                .into_iter()
                .flat_map(|part| visible::pieces(block, part))
                .collect::<Vec<_>>();
            let text = visible::text_without(&pieces, |style| {
                matches!(style, Style::Html | Style::Image(_))
            });
            let text = text.trim().replace(['\n', '\r'], " ");
            let slug = slug(&text);
            let mut anchor = slug.clone();
            while counts.contains_key(&anchor) {
                let count = counts.entry(slug.clone()).or_default();
                *count += 1;
                anchor = format!("{slug}-{count}");
            }
            counts.insert(anchor.clone(), 0);
            Some(Heading {
                level,
                text,
                anchor,
                range: markdown.range(index),
            })
        })
        .collect()
}

/// Returns the anchor of a heading before GitHub adds a number.
fn slug(text: &str) -> String {
    let text = text.nfc().collect::<String>().to_lowercase();
    REMOVED.replace_all(&text, "").replace(' ', "-")
}

/// Returns the tag at the start of the text after a `#`.
fn tag_name(text: &str) -> Option<&str> {
    let is_part = |character: char| {
        character.is_alphanumeric()
            || matches!(character, '_' | '-' | '/')
            || unicode_normalization::char::is_combining_mark(character)
    };
    let end = text
        .find(|character| !is_part(character))
        .unwrap_or(text.len());
    let name = text[..end].trim_end_matches(['/', '-']);
    // `#12` is an issue.
    name.contains(char::is_alphabetic).then_some(name)
}

fn is_module_line(source: &str) -> bool {
    ["import ", "export "]
        .iter()
        .any(|word| source.starts_with(word))
}

fn in_text(range: &Range<usize>, start: usize) -> Range<usize> {
    range.start + start..range.end + start
}

/// Returns the name of a file without its extension.
pub(super) fn file_stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str) -> Page {
        Page::new(Path::new("/a/name.md"), text, &Markdown::parse(text))
    }

    fn anchors(text: &str) -> Vec<String> {
        let headings = page(text).headings.into_iter();
        headings.map(|heading| heading.anchor).collect()
    }

    fn tags(text: &str) -> Vec<String> {
        let page = page(text);
        for tag in &page.tags {
            assert_eq!(page.text[tag.range.clone()], tag.name);
        }
        page.tags.into_iter().map(|tag| tag.name).collect()
    }

    #[test]
    fn anchors_follow_the_rules_of_github() {
        for (heading, expected) in [
            ("# Hello, World!", "hello-world"),
            ("# A  b", "a--b"),
            ("# `code` and *more*", "code-and-more"),
            ("# snake_case & co", "snake_case--co"),
            ("# 1.2 版の変更点（抜粋）", "12-版の変更点抜粋"),
            ("# データ・ベース", "データベース"),
            ("# [link](a.md) text", "link-text"),
            ("# <b>x</b> y", "x-y"),
            ("# ÄÖ", "äö"),
            ("# か\u{3099}", "が"),
            ("Title\n===", "title"),
            ("> ## In a quote", "in-a-quote"),
        ] {
            assert_eq!(anchors(heading), [expected], "{heading}");
        }
    }

    #[test]
    fn repeated_headings_get_numbers() {
        assert_eq!(anchors("# a\n# a\n# A\n# b"), ["a", "a-1", "a-2", "b"]);
        // The number is already in the text of another heading.
        assert_eq!(
            anchors("# a\n# a-1\n# a\n# a-1"),
            ["a", "a-1", "a-2", "a-1-1"]
        );
    }

    #[test]
    fn finds_the_title() {
        assert_eq!(page("---\ntitle: One\n---\n# Two").title, "One");
        assert_eq!(page("text\n\n## Two `x`\n\n# Three").title, "Two x");
        assert_eq!(page("#\n\ntext").title, "name");
    }

    #[test]
    fn finds_every_link() {
        let text = "\
[a](one.md \"t\") ![b](<two x.png>)\n\
\n\
> see [[three#x|t]] and [c][d], <https://a.example>\n\
\n\
[d]: four.md\n\
\n\
`[e](code.md)`\n\
\n\
| [f](five%20x.md) |\n|---|\n";
        let page = page(text);
        let links = page
            .links
            .iter()
            .map(|link| {
                (
                    link.kind,
                    link.is_image,
                    link.target.as_str(),
                    &text[link.destination.clone()],
                    &text[link.range.clone()],
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            links,
            [
                (
                    LinkKind::Inline,
                    false,
                    "one.md",
                    "one.md",
                    "[a](one.md \"t\")"
                ),
                (
                    LinkKind::Inline,
                    true,
                    "two x.png",
                    "two x.png",
                    "![b](<two x.png>)"
                ),
                (LinkKind::Wiki, false, "three#x", "three#x", "[[three#x|t]]"),
                (
                    LinkKind::Automatic,
                    false,
                    "https://a.example",
                    "https://a.example",
                    "<https://a.example>"
                ),
                (
                    LinkKind::Reference,
                    false,
                    "four.md",
                    "four.md",
                    "[d]: four.md"
                ),
                (
                    LinkKind::Inline,
                    false,
                    "five%20x.md",
                    "five%20x.md",
                    "[f](five%20x.md)"
                ),
            ]
        );
    }

    #[test]
    fn finds_tags_in_the_text() {
        assert_eq!(
            tags("---\ntags: [x]\n---\n#one two #two/sub, (#three)\n\n- **#四**、#five-\n"),
            ["x", "one", "two/sub", "three", "四", "five"]
        );
        for text in [
            "# heading",
            "issue #12",
            "C# a#b",
            "`#code`",
            "```\n#code\n```",
            "[a](#b) https://a.example/#c",
            "\\#a",
            "<b id=\"#a\">",
        ] {
            assert_eq!(tags(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn ignores_the_module_lines_of_jsx() {
        let text = "import A from './a'; // #x\n\n# Title\n\nimport #y";
        let page = Page::new(Path::new("a.mdx"), text, &Markdown::parse(text));
        assert_eq!(page.tags, []);
        assert_eq!(page.title, "Title");
    }

    #[test]
    fn the_ranges_of_every_document_are_valid() {
        let mut random = crate::testing::Random::new();
        for _ in 0..3000 {
            let text = random.text();
            let page = page(&text);
            let links = page.links.iter();
            let ranges = links.flat_map(|link| [link.range.clone(), link.destination.clone()]);
            for range in ranges.chain(page.headings.iter().map(|heading| heading.range.clone())) {
                assert!(text.get(range.clone()).is_some(), "{text:?} {range:?}");
            }
            for heading in &page.headings {
                assert_eq!(page.position_of(&heading.anchor), Some(heading.range.start));
            }
        }
    }

    #[test]
    fn finds_the_position_of_an_anchor() {
        let text = "# One\n\n<a id=\"Custom\"></a>\n\n## Two parts\n";
        let page = page(text);
        assert_eq!(page.position_of("two-parts"), text.find("##"));
        assert_eq!(page.position_of("Two parts"), text.find("##"));
        assert_eq!(page.position_of("Custom"), text.find("Custom"));
        assert_eq!(page.position_of("three"), None);
        assert!(page.has_anchor("Custom") && !page.has_anchor("Two parts"));
    }
}

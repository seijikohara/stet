//! Tests of the structure of complete documents.

use super::*;
use crate::testing::Random;

/// Describes the blocks in one line each: the containers, the kind, and the
/// finished form of the lines.
fn outline(text: &str) -> Vec<String> {
    let markdown = Markdown::parse(text);
    check(text, &markdown);
    markdown
        .blocks()
        .iter()
        .map(|block| {
            let containers = block.containers.iter().map(describe_container);
            let kind = match &block.kind {
                BlockKind::Paragraph => "p".to_owned(),
                BlockKind::Heading(level) => format!("h{level}"),
                BlockKind::Code(code) => {
                    format!("code({})", code.language.as_deref().unwrap_or(""))
                }
                BlockKind::Table(table) => format!("table({})", table.rows.len()),
                BlockKind::Definition(definition) => {
                    format!("definition({}={})", definition.label, definition.target)
                }
                BlockKind::CalloutTitle(title) => format!("title({})", title.name),
                kind => format!("{kind:?}").to_lowercase(),
            };
            let lines = block
                .lines()
                .into_iter()
                .filter(|line| !block.is_mark_line(line))
                .map(|line| block.present(line, false).text)
                .collect::<Vec<_>>();
            let prefix = containers.collect::<String>();
            format!("{prefix}{kind}: {}", lines.join("/"))
        })
        .collect()
}

/// A mark with `*` starts in the block.
fn describe_container(container: &Container) -> String {
    let start = |marker: &Option<_>| if marker.is_some() { "*" } else { "" };
    match container {
        Container::Quote { callout: None } => "> ".to_owned(),
        Container::Quote {
            callout: Some(callout),
        } => format!("{callout:?}> "),
        Container::Item(item) => {
            let sign = item
                .number
                .map_or("-".to_owned(), |number| number.to_string());
            let task = item
                .task
                .map_or("", |is_done| if is_done { "[x]" } else { "[ ]" });
            format!("{sign}{task}{} ", start(&item.marker))
        }
        Container::Footnote { label, marker } => format!("^{label}{} ", start(marker)),
    }
}

/// Checks the rules that every document must follow.
fn check(text: &str, markdown: &Markdown) {
    let sources = markdown.blocks().iter().map(|block| block.source.as_str());
    assert_eq!(sources.collect::<String>(), text);
    assert!(!markdown.blocks().is_empty());
    for (index, block) in markdown.blocks().iter().enumerate() {
        let range = markdown.range(index);
        assert_eq!(&text[range.clone()], block.source);
        assert_eq!(markdown.block_at(range.start), index, "{text:?}");
        let end = block.source.len();
        let mut last = 0;
        for mark in &block.marks {
            assert!(
                last <= mark.start && mark.start < mark.end && mark.end <= end,
                "{block:#?}"
            );
            last = mark.end;
        }
        let mut last = 0;
        for span in &block.spans {
            let (outer, inner) = (&span.range, &span.content);
            assert!(last <= outer.start, "{block:#?}");
            assert!(
                outer.start <= inner.start && inner.end <= outer.end,
                "{block:#?}"
            );
            assert!(inner.start <= inner.end && outer.end <= end, "{block:#?}");
            let mut parts = vec![outer, inner];
            if let Style::Link(link) | Style::Image(link) = &span.style {
                parts.extend(&link.destination);
            }
            for part in parts {
                assert!(block.source.get(part.clone()).is_some(), "{block:#?}");
            }
            last = outer.start;
        }
        for part in block.lines().into_iter().chain(block.text_ranges()) {
            let shown = block.present(part.clone(), true);
            assert_eq!(shown.text, block.source[part.clone()], "{block:#?}");
            let hidden = block.present(part.clone(), false);
            let covered = hidden.runs.iter().map(|run| run.range.len());
            assert_eq!(covered.sum::<usize>(), hidden.text.len());
            for position in 0..=hidden.text.len() {
                assert!((part.start..=part.end).contains(&hidden.to_source(position)));
            }
            for position in part.clone() {
                assert!(hidden.to_visible(position) <= hidden.text.len());
            }
        }
        if let BlockKind::Table(table) = &block.kind {
            for row in &table.rows {
                assert_eq!(row.len(), table.alignments.len());
            }
        }
        if let BlockKind::Code(code) = &block.kind {
            assert!(code.lines.iter().all(|line| line.end <= end));
        }
    }
}

#[test]
fn an_empty_document_has_one_empty_line() {
    assert_eq!(outline(""), ["blank: "]);
    assert_eq!(outline("\n"), ["blank: ", "blank: "]);
    assert_eq!(outline("a"), ["p: a"]);
    assert_eq!(outline("a\n"), ["p: a", "blank: "]);
}

#[test]
fn headings() {
    assert_eq!(
        outline("# One\n## Two ##  \nThree\nlines\n---\n#\n####### Seven"),
        [
            "h1: One",
            "h2: Two",
            "h2: Three/lines",
            "h1: ",
            "p: ####### Seven"
        ]
    );
}

#[test]
fn front_matter() {
    assert_eq!(
        outline("---\ntitle: a\n\ntags: [b]\n---\n# One"),
        ["frontmatter: title: a//tags: [b]", "h1: One"]
    );
    // The lines appear only at the start.
    assert_eq!(outline("a\n\n---\nb: c\n---")[3], "h2: b: c");
    assert_eq!(outline("---\n\na\n")[0], "rule: ---");
    assert_eq!(outline("---\na: b\n")[0], "rule: ---");
}

#[test]
fn lists() {
    assert_eq!(
        outline("- a\n  b\n- [x] c\n  - d\n\n    e\n1. f\n1. g\n-\n"),
        [
            "-* p: a/b",
            "-[x]* p: c",
            "-[x] -* p: d",
            "-[x] - blank: ",
            "-[x] - p: e",
            "1* p: f",
            "2* p: g",
            "-* p: ",
            "blank: ",
        ]
    );
    // One line can start several lists.
    assert_eq!(outline("- - a\n  - b"), ["-* -* p: a", "- -* p: b"]);
    assert_eq!(outline("7) \\*a"), ["7* p: *a"]);
}

#[test]
fn an_item_can_start_with_code() {
    assert_eq!(
        outline("-     a\n      b\n\n  c"),
        ["-* code(): a/b", "- blank: ", "- p: c"]
    );
    assert_eq!(outline("1.\ta\n\n\tb"), ["1* p: a", "1 blank: ", "1 p: b"]);
}

/// The user types the mark of a list below a paragraph.
#[test]
fn an_item_without_text_does_not_change_the_paragraph() {
    assert_eq!(outline("a\n- "), ["p: a", "-* p: "]);
    assert_eq!(
        outline("- a\n  - \n- b"),
        ["-* p: a", "- -* p: ", "-* p: b"]
    );
    assert_eq!(outline("> a\n> 1. \n"), ["> p: a", "> 1* p: ", "blank: "]);
    // The next key does not change the structure.
    assert_eq!(outline("a\n- b"), ["p: a", "-* p: b"]);
    // These lines have another meaning.
    assert_eq!(outline("a\n-"), ["h2: a"]);
    assert_eq!(outline("a\n2. "), ["p: a/2. "]);
}

#[test]
fn quotes_and_callouts() {
    assert_eq!(
        outline("> a\nb\n>\n> - c\n>   d\n\n> [!WARNING]\n> e\n"),
        [
            "> p: a/b",
            "> blank: ",
            "> -* p: c/d",
            "blank: ",
            "Warning> title(Warning): [!WARNING]",
            "Warning> p: e",
            "blank: ",
        ]
    );
    // Only the first line of the quote is a title.
    assert_eq!(outline("> [!NOTE]\n> a\n>\n> [b]\n")[3], "Note> p: [b]");
}

#[test]
fn a_name_below_the_first_line_belongs_to_a_quote() {
    for (text, name) in [
        (">\n> [!NOTE]\n> a", "[!NOTE]"),
        (">\n> [!info] A\n> a", "[!info] A"),
        (">\r\n> [!info]\r\n> a", "[!info]"),
    ] {
        let paragraph = format!("> p: {name}/a");
        assert_eq!(outline(text), ["> blank: ".to_owned(), paragraph], "{text}");
    }
    // The first line of the inner quote has the name.
    assert_eq!(
        outline(">\n> > [!info]\n> > a\n")[1],
        "> Other> title(Info): [!info]"
    );
}

#[test]
fn callouts_with_other_names() {
    assert_eq!(
        outline("> [!info]\n> a\n> - b\n\n> [!my-TYPE]-\n> # c\n\n> [!注意]+  A **b** #\n"),
        [
            "Other> title(Info): [!info]",
            "Other> p: a",
            "Other> -* p: b",
            "blank: ",
            "Other> title(My-type): [!my-TYPE]-",
            "Other> h1: c",
            "blank: ",
            "Other> title(注意): A b #",
            "blank: ",
        ]
    );
    // The signs of Obsidian and a title do not change the kinds of GitHub.
    assert_eq!(
        outline("- > [!tip]- Use [a](b.md)\n  > > [!CAUTION] c\n  > > ---"),
        [
            "-* Tip> title(Tip): Use a",
            "- Tip> Caution> title(Caution): c",
            "- Tip> Caution> rule: ---",
        ]
    );
    let front_matter = "---\na: b\n---\r\n> [!info] A\r\n> b\r\n";
    assert_eq!(
        outline(front_matter)[1..3],
        ["Other> title(Info): A", "Other> p: b"]
    );
    for (text, expected) in [
        ("> [!info](a.md)", "> p: !info"),
        ("> [!info]: a", "> definition(!info=a): [!info]: a"),
        ("> \\[!info]", "> p: [!info]"),
        ("> a\n> [!info]", "> p: a/[!info]"),
        ("> `[!info]`", "> p: [!info]"),
        ("[!info]", "p: [!info]"),
        ("> ```\n> [!info]", "> code(): [!info]"),
        ("> [!]", "> p: [!]"),
    ] {
        assert_eq!(outline(text), [expected], "{text}");
    }
}

#[test]
fn code_blocks() {
    assert_eq!(
        outline("```rust ignore\nfn a() {\n    b\n}\n```\n~~~\n```\n~~~"),
        ["code(rust): fn a() {/    b/}", "code(): ```"]
    );
    assert_eq!(
        outline("- ```sh\n  a\n    b\n\n  ```\n- c"),
        ["-* code(sh): a/  b/", "-* p: c"]
    );
    assert_eq!(outline("> ```\n> a\n> ```"), ["> code(): a"]);
    assert_eq!(
        outline("  ```\n    a\n b\n  ```"),
        ["code(): /  a/b/"].map(|line| line.replace(": /", ": ").trim_end_matches('/').to_owned())
    );
    assert_eq!(
        outline("    a\n      b\n\n    c\nd"),
        ["code(): a/  b//c", "p: d"]
    );
    // The fence has no end.
    assert_eq!(outline("```\na\n\n"), ["code(): a/", "blank: "]);
    assert_eq!(outline("```"), ["code(): "]);
}

#[test]
fn tables() {
    let text = "| a | b\\|c |\n|:--|:-:|\n| `x|y` | **z** |\n| only |\n";
    let markdown = Markdown::parse(text);
    check(text, &markdown);
    let block = &markdown.blocks()[0];
    let BlockKind::Table(table) = &block.kind else {
        panic!("{block:#?}");
    };
    assert_eq!(table.alignments, [Alignment::Left, Alignment::Center]);
    let cells = |row: usize| {
        table.rows[row]
            .iter()
            .map(|cell| block.present(cell.clone(), false).text)
            .collect::<Vec<_>>()
    };
    assert_eq!(cells(0), ["a", "b|c"]);
    // A bar separates the cells also inside a code span.
    assert_eq!(cells(1), ["`x", "y`"]);
    assert_eq!(cells(2), ["only", ""]);
    // The table needs the backslash, and the reader does not see it.
    let escaped = Markdown::parse("| `a\\|b` |\n|---|");
    assert_eq!(escaped.blocks()[0].visible_text(), "a|b");
    let lines = block.lines();
    let hidden = lines.iter().map(|line| block.is_mark_line(line));
    assert_eq!(hidden.collect::<Vec<_>>(), [false, true, false, false]);
}

#[test]
fn definitions_and_footnotes() {
    assert_eq!(
        outline(
            "[a] and [^1]\n\n[a]: <b c> \"title\"\n[a]: d\n[e]:\n  f\ng\n\n[^1]: note\n    more\n"
        ),
        [
            "p: a and 1",
            "blank: ",
            "definition(a=b c): [a]: <b c> \"title\"",
            "definition(a=d): [a]: d",
            "definition(e=f): [e]:/  f",
            "p: g",
            "blank: ",
            "^1* p: note/more",
            "blank: ",
        ]
    );
}

#[test]
fn html_blocks_keep_their_text() {
    assert_eq!(
        outline("<div>\n  <b>a</b>\n</div>\n\nb<br>"),
        ["html: <div>/  <b>a</b>/</div>", "blank: ", "p: b<br>"]
    );
}

#[test]
fn a_file_can_mix_line_breaks() {
    assert_eq!(
        outline("# a\r\nb\rc\n\r\n- d\r\n"),
        ["h1: a", "p: b/c", "blank: ", "-* p: d", "blank: "]
    );
}

#[test]
fn returns_the_text_without_marks() {
    let visible = |text: &str| Markdown::parse(text).blocks()[0].visible_text();
    assert_eq!(visible("## A **b** [c](d) ##"), "A b c");
    assert_eq!(visible("| *a* | b |\n|---|---|"), "a\tb");
    assert_eq!(visible("> a\n> b"), "a\nb");
    assert_eq!(visible("```\na\n```"), "");
}

/// Returns the notation, the target, and the source of the target of each link.
fn links(text: &str) -> Vec<(LinkKind, String, Option<String>)> {
    let markdown = Markdown::parse(text);
    check(text, &markdown);
    let blocks = markdown.blocks().iter();
    blocks
        .flat_map(|block| {
            block.spans.iter().filter_map(|span| match &span.style {
                Style::Link(link) | Style::Image(link) => {
                    let destination = link.destination.clone();
                    let source = destination.map(|range| block.source[range].to_owned());
                    Some((link.kind, link.target.clone(), source))
                }
                _ => None,
            })
        })
        .collect()
}

#[test]
fn links_have_the_position_of_their_target() {
    use LinkKind::{Automatic, Inline, Reference, Wiki};
    for (text, kind, target, source) in [
        ("[a](b.md)", Inline, "b.md", Some("b.md")),
        (
            "> x\n> [a *b*]( <b c.md> 'title')",
            Inline,
            "b c.md",
            Some("b c.md"),
        ),
        ("[a](b(1).md \"t\")", Inline, "b(1).md", Some("b(1).md")),
        ("[](b.md)", Inline, "b.md", Some("b.md")),
        ("[a]()", Inline, "", Some("")),
        ("[a](b\\_c.md)", Inline, "b_c.md", Some("b\\_c.md")),
        ("![alt](図.png)", Inline, "図.png", Some("図.png")),
        ("[a][b]\n\n[b]: c.md", Reference, "c.md", None),
        ("[b][]\n\n[b]: c.md", Reference, "c.md", None),
        ("[[a b#c]]", Wiki, "a b#c", Some("a b#c")),
        ("[[a|b]]", Wiki, "a", Some("a")),
        ("![[a.png]]", Wiki, "a.png", Some("a.png")),
        // The parser does not report the text of the image.
        ("[![[a.png]]](b.md)", Inline, "b.md", Some("b.md")),
        ("| [[a\\|b]] |\n|---|", Wiki, "a", Some("a")),
        (
            "<http://a.example>",
            Automatic,
            "http://a.example",
            Some("http://a.example"),
        ),
        (
            "<a@b.example>",
            Automatic,
            "mailto:a@b.example",
            Some("a@b.example"),
        ),
    ] {
        let source = source.map(str::to_owned);
        assert_eq!(links(text), [(kind, target.to_owned(), source)], "{text}");
    }
}

#[test]
fn finds_urls_without_marks() {
    let targets = |text: &str| {
        links(text)
            .into_iter()
            .map(|(_, target, _)| target)
            .collect::<Vec<_>>()
    };
    for (text, target) in [
        (
            "see https://a.example/b_c_d?x=1&y=2.",
            "https://a.example/b_c_d?x=1&y=2",
        ),
        ("(https://a.example/b_(c))", "https://a.example/b_(c)"),
        ("**https://a.example**", "https://a.example"),
        ("https://a.example/_b_/c", "https://a.example/_b_/c"),
        ("詳細はhttps://a.example/bを参照", "https://a.example/b"),
        ("www.example.com/a, b", "http://www.example.com/a"),
        ("mail me@example.com.", "mailto:me@example.com"),
        ("| https://a.example |\n|---|", "https://a.example"),
        ("# HTTP://a.example", "HTTP://a.example"),
    ] {
        assert_eq!(targets(text), [target], "{text}");
    }
    for text in [
        "`https://a.example`",
        "    https://a.example",
        "xhttps://a.example",
        "https://",
        "a@b",
        "@a.b",
        "12:30 a.b www.",
        "awww.example.com",
    ] {
        assert_eq!(targets(text), Vec::<String>::new(), "{text}");
    }
    // The text of a link is not a second link.
    assert_eq!(targets("[https://a.example](b)"), ["b"]);
}

#[test]
fn an_edit_changes_only_its_block() {
    let text = "# Title\n\nfirst\n\n- a\n- b\n\nlast\n";
    let mut markdown = Markdown::parse(text);
    let old = markdown.clone();
    let change = markdown.update(&text.replace("first", "first!"));
    assert_eq!(
        change,
        BlockChange {
            old: 2..3,
            new: 2..3
        }
    );
    // The later blocks moved, but they are the same objects.
    for index in [0, 1, 3, 4, 5, 6, 7, 8] {
        assert!(Arc::ptr_eq(&markdown.blocks()[index], &old.blocks()[index]));
    }
    assert_eq!(markdown.range(3).start, old.range(3).start + 1);

    let change = markdown.update(&text.replace("first\n", "first\n\nnew\n"));
    assert_eq!(
        change,
        BlockChange {
            old: 2..3,
            new: 2..5
        }
    );
    let change = markdown.update(text);
    assert_eq!(
        change,
        BlockChange {
            old: 4..6,
            new: 4..4
        }
    );
    let change = markdown.update(text);
    assert_eq!((change.old.len(), change.new.len()), (0, 0));
}

#[test]
fn a_definition_changes_the_links_that_use_it() {
    let mut markdown = Markdown::parse("[a]\n\nb\n\n[a]: c");
    let change = markdown.update("[a]\n\nb\n\n[a]: d");
    assert_eq!(change.new, 0..5);
}

#[test]
fn an_edit_in_a_long_list_keeps_the_later_items() {
    let text = "- a\n".repeat(100);
    let mut markdown = Markdown::parse(&text);
    let change = markdown.update(&format!("- b\n{text}"));
    assert_eq!((change.old.len(), change.new.len()), (1, 2));
}

/// Returns the text that the parser reports, without white space.
fn reported_text(text: &str) -> String {
    use pulldown_cmark::{Event, Tag, TagEnd};
    let mut is_inside_block = false;
    let mut result = String::new();
    let text = builder::with_line_feeds(text);
    let callouts = callout::find(&text, builder::options());
    let text = callout::as_headings(text, &callouts);
    for event in pulldown_cmark::Parser::new_ext(&text, builder::options()) {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) => is_inside_block = true,
            Event::End(TagEnd::CodeBlock | TagEnd::HtmlBlock) => is_inside_block = false,
            Event::Text(part)
            | Event::Code(part)
            | Event::InlineHtml(part)
            | Event::FootnoteReference(part)
                if !is_inside_block =>
            {
                result.push_str(&part);
            }
            _ => {}
        }
    }
    result.retain(|character| !character.is_whitespace());
    result
}

/// Returns the finished form of the paragraphs, the headings, and the tables,
/// without white space.
fn presented_text(markdown: &Markdown) -> String {
    let blocks = markdown.blocks().iter();
    let mut result = blocks
        .flat_map(|block| {
            let parts = block.text_ranges().into_iter();
            parts.map(|part| block.present(part, false).text)
        })
        .collect::<String>();
    result.retain(|character| !character.is_whitespace());
    result
}

/// The parser cuts the start of a part that has the bar of a wiki link inside.
#[test]
fn a_bar_can_be_inside_an_image_in_a_wiki_link() {
    for (text, visible) in [
        ("[[![図|幅](図.png)]]", "幅"),
        ("[[![a|b](a.png)]]", "b"),
        ("[[![図|２００](a.png)]]", "２００"),
        ("[[![図|幅](図.png)|説明]]", "幅|説明"),
        ("[[メモ ![図|小](a.png)]]", "小"),
        ("[[![|２]()]]", "２"),
    ] {
        let markdown = Markdown::parse(text);
        check(text, &markdown);
        let block = &markdown.blocks()[0];
        assert_eq!(block.present(0..text.len(), false).text, visible, "{text}");
    }
    let markdown = Markdown::parse("[[![図|幅](図.png)]]");
    let [link, image] = markdown.blocks()[0].spans.as_slice() else {
        panic!("{markdown:?}");
    };
    assert!(matches!(&link.style, Style::Link(link) if link.kind == LinkKind::Wiki));
    let Style::Image(target) = &image.style else {
        panic!("{image:?}");
    };
    let source = &markdown.blocks()[0].source;
    assert_eq!(target.target, "図.png");
    assert_eq!(&source[target.destination.clone().unwrap()], "図.png");
}

#[test]
fn nested_links_follow_the_rules() {
    const DOCUMENTS: usize = 20_000;
    let mut random = Random::new();
    for _ in 0..DOCUMENTS {
        let text = random.nested_marks();
        let markdown = Markdown::parse(&text);
        check(&text, &markdown);
    }
}

/// Combines parts of the notation in many orders. The rules must hold for each
/// text, and an update must have the same result as a new document.
#[test]
fn unusual_documents_follow_the_rules() {
    const DOCUMENTS: usize = 4000;
    let mut random = Random::new();
    for _ in 0..DOCUMENTS {
        let mut parts = random.document();
        let text = parts.concat();
        let mut markdown = Markdown::parse(&text);
        check(&text, &markdown);
        // The builder and the parser differ in these places on purpose.
        // - Marks inside a URL without marks are part of the URL.
        // - A line with only the mark of an item starts an item.
        // - The title of a callout can end with `#`. The parser reads it as a heading.
        // The parser can lose text next to a wiki link with unusual brackets, and it
        // reports the marks of a quote inside a comment.
        let is_unfinished_item = |line: &str| {
            let line = line.trim_end_matches([' ', '\t']);
            ["-", "+", "*", "1."]
                .iter()
                .any(|mark| line.ends_with(mark))
        };
        let is_title_with_sign =
            |line: &str| line.contains("[!") && line.trim_ascii_end().ends_with('#');
        let differs = ["www.a.b", "[[", "<!--"]
            .iter()
            .any(|part| text.contains(part))
            || text.split(['\n', '\r']).any(is_unfinished_item)
            || text.split(['\n', '\r']).any(is_title_with_sign);
        if markdown.blocks()[0].kind != BlockKind::FrontMatter && !differs {
            assert_eq!(presented_text(&markdown), reported_text(&text), "{text:?}");
        }
        let position = random.below(parts.len());
        parts[position] = random.part();
        let text = parts.concat();
        markdown.update(&text);
        assert_eq!(markdown, Markdown::parse(&text));
    }
}

//! The rules for headings and links.

use crate::{Finding, ProseKind, Rule, SpanKind, text::Text};

/// Link texts that do not describe the target, in lower case.
const EMPTY_LINK_TEXTS: &[&str] = &[
    "click here",
    "click this link",
    "details",
    "here",
    "learn more",
    "link",
    "more",
    "read more",
    "see here",
    "this",
    "this link",
    "this one",
    "this page",
    "こちら",
    "こちらのページ",
    "こちらのリンク",
    "こちらをクリック",
    "ここ",
    "ここをクリック",
    "このページ",
    "このリンク",
    "リンク",
    "詳細",
    "詳細はこちら",
    "詳しくはこちら",
];

/// Reviews the levels of the headings.
pub(crate) fn review_headings(texts: &[Text], findings: &mut Vec<Finding>) {
    let mut previous: Option<u8> = None;
    for text in texts {
        let ProseKind::Heading { level } = text.prose.kind else {
            continue;
        };
        if let Some(previous) = previous.filter(|previous| level > previous + 1) {
            let expected = previous + 1;
            findings.push(text.finding(
                Rule::HeadingLevel,
                &(0..text.visible.len()),
                format!("This heading has level {level}, but the heading before it has level {previous}."),
                format!("Use level {expected}, or add a heading of level {expected} before it."),
            ));
        }
        previous = Some(level);
    }
}

/// Reviews the texts of the links in a block.
pub(crate) fn review_links(text: &Text, findings: &mut Vec<Finding>) {
    let links = text
        .prose
        .spans
        .iter()
        .filter(|span| span.kind == SpanKind::Link);
    for link in links {
        let range = text.visible_range(&link.range);
        let Some(content) = text.lower.get(range.clone()) else {
            continue;
        };
        if EMPTY_LINK_TEXTS.contains(&content.trim().trim_end_matches(['.', '。', '…'])) {
            findings.push(text.finding(
                Rule::LinkText,
                &range,
                format!(
                    "The link text “{}” does not tell where the link goes.",
                    text.visible[range.clone()].trim()
                ),
                "Use the title or the topic of the target as the link text.",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Prose,
        ProseKind::{Heading, Paragraph},
        Rule, Settings, Span, SpanKind, review,
        testing::found_in_blocks,
    };

    #[test]
    fn finds_headings_that_skip_a_level() {
        let blocks = [
            (Heading { level: 2 }, "First"),
            (Heading { level: 4 }, "Second"),
            (Paragraph, "Text."),
            (Heading { level: 5 }, "Third"),
            (Heading { level: 1 }, "Fourth"),
            (Heading { level: 2 }, "Fifth"),
        ];
        assert_eq!(found_in_blocks(Rule::HeadingLevel, &blocks), ["Second"]);
    }

    /// Returns whether the review finds a problem with the link text.
    fn is_empty_link(text: &str) -> bool {
        let document = format!("See [{text}](url).");
        let link = 5..5 + text.len();
        let mut prose = Prose::new(Paragraph, 0, &document);
        for (range, kind) in [
            (4..5, SpanKind::Syntax),
            (link.clone(), SpanKind::Link),
            (link.end..link.end + 6, SpanKind::Syntax),
        ] {
            prose.spans.push(Span { range, kind });
        }
        let findings = review(&[prose], &Settings::default());
        let finding = findings
            .iter()
            .find(|finding| finding.rule == Rule::LinkText);
        finding.is_some_and(|finding| finding.range == link)
    }

    #[test]
    fn finds_links_that_hide_their_target() {
        for text in ["click here", "Here", "こちら", "詳細はこちら"] {
            assert!(is_empty_link(text), "{text}");
        }
        for text in ["the guide", "here is the guide", "設定の詳細", "x"] {
            assert!(!is_empty_link(text), "{text}");
        }
    }
}

//! The links in the HTML of a page.

use std::{ops::Range, sync::LazyLock};

use regex::{Captures, Regex};

/// The target of an attribute in HTML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HtmlLink {
    pub(super) is_image: bool,
    /// The value without escapes.
    pub(super) target: String,
    /// The bytes of the tag.
    pub(super) range: Range<usize>,
    /// The bytes of the value without its quotation marks.
    pub(super) destination: Range<usize>,
}

/// The elements with a link, and the parts whose tags have no effect.
static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?isx)
        <!--.*?(?:-->|\z)
        | <(?:script|style|textarea|title)\b.*?(?:</(?:script|style|textarea|title)|\z)
        | <(?<name>a|img)(?<attributes>\s(?:[^>"']|"[^"]*"|'[^']*')*)>
        "#,
    )
    .expect("the expression is valid")
});

static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?x)
        (?<name>[^\s"'<>/=]+)
        (?:\s*=\s*(?:"(?<double>[^"]*)"|'(?<single>[^']*)'|(?<bare>[^\s"'=<>`]+)))?
        "#,
    )
    .expect("the expression is valid")
});

/// The character references that a writer needs in an attribute, and the numbers.
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"&(?:(?<name>amp|lt|gt|quot|apos)|#(?<decimal>\d{1,7})|#[xX](?<hex>[\da-fA-F]{1,6}));",
    )
    .expect("the expression is valid")
});

/// Returns the values of `<a href>` and `<img src>`, in the order of the text.
pub(super) fn links(html: &str) -> impl Iterator<Item = HtmlLink> + '_ {
    TAG.captures_iter(html).filter_map(|tag| {
        let is_image = tag.name("name")?.as_str().eq_ignore_ascii_case("img");
        let attributes = tag.name("attributes")?;
        let name = if is_image { "src" } else { "href" };
        // A browser uses the first attribute with the name.
        let attribute = ATTRIBUTE
            .captures_iter(attributes.as_str())
            .find(|attribute| attribute["name"].eq_ignore_ascii_case(name))?;
        let mut values = ["double", "single", "bare"].into_iter();
        let value = values.find_map(|kind| attribute.name(kind))?;
        let text = value.as_str().trim_ascii();
        let indentation = value.len() - value.as_str().trim_ascii_start().len();
        let start = attributes.start() + value.start() + indentation;
        (!text.is_empty()).then(|| HtmlLink {
            is_image,
            target: unescaped(text),
            range: tag.get_match().range(),
            destination: start..start + text.len(),
        })
    })
}

/// Returns the value of an attribute without its character references.
fn unescaped(value: &str) -> String {
    let character = |reference: &Captures<'_>| {
        let number = |kind, base| {
            let digits = reference.name(kind)?.as_str();
            char::from_u32(u32::from_str_radix(digits, base).ok()?)
        };
        match reference.name("name").map(|name| name.as_str()) {
            Some("amp") => Some('&'),
            Some("lt") => Some('<'),
            Some("gt") => Some('>'),
            Some("quot") => Some('"'),
            Some("apos") => Some('\''),
            _ => number("decimal", 10).or_else(|| number("hex", 16)),
        }
    };
    let replaced = REFERENCE.replace_all(value, |reference: &Captures<'_>| {
        character(reference).map_or_else(|| reference[0].to_owned(), String::from)
    });
    replaced.into_owned()
}

/// Returns a text with the character references that every attribute accepts.
pub(super) fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace(' ', "%20")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_values_of_both_elements() {
        let html = "<p><a class=\"b\" HREF='a.md'>x</a> <IMG alt=\"a > b\" src=b.png>\
                    <a\n  href = \" c.md \"\n>y</a><img src=\"d.png\"/>\
                    <a href=\"x&amp;y&#35;z&#x41;.md\" href=\"e.md\"></a>";
        let found: Vec<_> = links(html)
            .map(|link| {
                assert!(html[link.range.clone()].starts_with('<'));
                assert!(html[link.range].ends_with('>'));
                (link.is_image, link.target, &html[link.destination])
            })
            .collect();
        let expected = [
            (false, "a.md", "a.md"),
            (true, "b.png", "b.png"),
            (false, "c.md", "c.md"),
            (true, "d.png", "d.png"),
            (false, "x&y#zA.md", "x&amp;y&#35;z&#x41;.md"),
        ];
        let expected = expected.map(|(is_image, target, source)| (is_image, target.into(), source));
        assert_eq!(found, expected);
    }

    #[test]
    fn skips_the_other_tags_and_attributes() {
        for html in [
            "<!-- <a href=\"a.md\"> -->",
            "<!-- <a href=\"a.md\">",
            "<script>'<a href=\"a.md\">'</script>",
            "<area href=\"a.md\"><abbr href=\"a.md\"><a data-href=\"a.md\">",
            "<a title=\"href='a.md'\">",
            "<a href><a href=\"\"><a href=\"a.md\"",
            "<img href=\"a.md\">",
            "</a href=\"a.md\">",
        ] {
            assert_eq!(links(html).count(), 0, "{html}");
        }
    }
}

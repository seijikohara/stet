//! The title and the tags in front matter.
//!
//! The module reads only two keys, so it does not contain a complete YAML parser.

use std::ops::Range;

use super::page::Tag;
use crate::text;

const TITLE_KEY: &str = "title";

/// Obsidian accepts both keys.
const TAG_KEYS: [&str; 2] = ["tags", "tag"];

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct FrontMatter {
    pub title: Option<String>,
    pub tags: Vec<Tag>,
}

/// Reads front matter that starts at the start of the document.
pub(super) fn read(source: &str) -> FrontMatter {
    let mut result = FrontMatter::default();
    let lines = text::lines(source).collect::<Vec<_>>();
    let is_continuation = |line: &Range<usize>| {
        let text = &source[line.clone()];
        text.is_empty() || text.starts_with([' ', '\t', '#', ']']) || is_item(text)
    };
    for (index, line) in lines.iter().enumerate() {
        let text = &source[line.clone()];
        let Some((key, value)) = text.split_once(':') else {
            continue;
        };
        if is_continuation(line) || !(value.is_empty() || value.starts_with([' ', '\t'])) {
            continue;
        }
        let first = line.end - value.len()..line.end;
        let others = lines[index + 1..]
            .iter()
            .take_while(|line| is_continuation(line));
        let values = std::iter::once(first)
            .chain(others.cloned())
            .map(|line| text::trimmed(source, line))
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>();
        let key = key.trim_matches(['"', '\'', ' ']);
        if key == TITLE_KEY {
            result.title = title(source, &values);
        } else if TAG_KEYS.contains(&key) {
            result.tags.extend(tags(source, &values));
        }
    }
    result
}

/// Returns whether the line is an item of a list. The end of the front matter is
/// not an item.
fn is_item(line: &str) -> bool {
    line == "-" || line.starts_with("- ")
}

fn title(source: &str, values: &[Range<usize>]) -> Option<String> {
    let mut lines = values.iter().map(|line| &source[line.clone()]).peekable();
    // A block of text starts with one of these signs, such as `>-`.
    lines.next_if(|line| line.starts_with(['|', '>']));
    let value = lines.collect::<Vec<_>>().join(" ");
    let value = if let Some(quoted) = value.strip_prefix('"') {
        let mut characters = quoted.chars();
        let mut result = String::new();
        while let Some(character) = characters.next() {
            match character {
                '"' => break,
                '\\' => result.extend(characters.next()),
                _ => result.push(character),
            }
        }
        result
    } else if let Some(quoted) = value.strip_prefix('\'') {
        // Two quotation marks represent one.
        let inner = quoted.replace("''", "\0");
        inner
            .split('\'')
            .next()
            .unwrap_or_default()
            .replace('\0', "'")
    } else {
        without_comment(&value).to_owned()
    };
    let value = value.trim();
    (!matches!(value, "" | "~" | "null")).then(|| value.to_owned())
}

fn without_comment(value: &str) -> &str {
    if value.starts_with('#') {
        return "";
    }
    value.split(" #").next().unwrap_or_default().trim_end()
}

fn tags(source: &str, values: &[Range<usize>]) -> Vec<Tag> {
    let is_list = values
        .iter()
        .any(|line| source[line.clone()].starts_with('['));
    values
        .iter()
        .flat_map(|line| {
            let text = &source[line.clone()];
            // A hash directly before a word belongs to the tag.
            let end = text.find(" # ").unwrap_or(text.len());
            let is_item = is_item(text);
            let is_separator = move |character: char| {
                matches!(character, ',' | '[' | ']') || (character == ' ' && !is_item && !is_list)
            };
            let start = if is_item { 1 } else { 0 };
            let mut position = line.start + start;
            text[start..end]
                .split(is_separator)
                .map(|part| {
                    let range = position..position + part.len();
                    position = range.end + 1;
                    range
                })
                .collect::<Vec<_>>()
        })
        .filter_map(|range| {
            let part = &source[range.clone()];
            let is_around = |character: char| {
                character.is_ascii_whitespace() || matches!(character, '"' | '\'' | '#')
            };
            let start = range.end - part.trim_start_matches(is_around).len();
            let name = part.trim_matches(is_around);
            (!name.is_empty()).then(|| Tag {
                name: name.to_owned(),
                range: start..start + name.len(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title_of(yaml: &str) -> Option<String> {
        read(&format!("---\n{yaml}\n---\n")).title
    }

    fn tags_of(yaml: &str) -> Vec<String> {
        let source = format!("---\n{yaml}\nother: x\n---\n");
        let tags = read(&source).tags;
        for tag in &tags {
            assert_eq!(source[tag.range.clone()], tag.name);
        }
        tags.into_iter().map(|tag| tag.name).collect()
    }

    #[test]
    fn reads_the_title() {
        for (yaml, expected) in [
            ("title: 使い方", Some("使い方")),
            ("a: b\ntitle: One: two # comment", Some("One: two")),
            ("title: \"A \\\"b\\\"\" # c", Some("A \"b\"")),
            ("title: 'It''s'", Some("It's")),
            ("title: C# guide", Some("C# guide")),
            ("title: >-\n  one\n  two\nb: c", Some("one two")),
            ("title:", None),
            ("title: null", None),
            ("title:x", None),
            ("page:\n  title: inner", None),
            ("subtitle: x", None),
        ] {
            assert_eq!(title_of(yaml).as_deref(), expected, "{yaml}");
        }
    }

    #[test]
    fn reads_every_form_of_the_tags() {
        for (yaml, expected) in [
            ("tags: [a, \"b c\", '#d']", vec!["a", "b c", "d"]),
            (
                "tags:\n  - a\n  - b c # note\n  - 日本語",
                vec!["a", "b c", "日本語"],
            ),
            ("tags:\n- a\n- b", vec!["a", "b"]),
            ("tags: [\n  a,\n  b\n]", vec!["a", "b"]),
            ("tags: a, b", vec!["a", "b"]),
            ("tags: a b", vec!["a", "b"]),
            ("tag: a/b", vec!["a/b"]),
            ("tags:", vec![]),
            ("tags: []", vec![]),
            ("mytags: [a]", vec![]),
        ] {
            assert_eq!(tags_of(yaml), expected, "{yaml}");
        }
    }
}

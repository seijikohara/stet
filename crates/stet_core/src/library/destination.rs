//! The text of a link to a file.

use std::path::{Component, Path};

use unicode_normalization::UnicodeNormalization as _;

use super::{
    Destination, Index, PageLink, html,
    index::{FileKind, is_same_path},
    resolve::{WIKI_EXTENSION, joined},
};
use crate::{
    markdown::LinkKind,
    url::{self, decode, encode},
};

/// The way in which the user wrote the target of a link.
#[derive(Clone, Copy, Debug, Default)]
struct Notation<'a> {
    /// Whether `<` and `>` are around the target, which then can contain spaces.
    is_bracketed: bool,
    /// Whether the target has escapes instead of the characters outside ASCII.
    escapes_unicode: bool,
    /// Whether the target is an attribute in HTML.
    is_html: bool,
    /// Whether the target starts with `./`.
    has_dot: bool,
    /// The folder where a target with a slash at the start starts.
    base: Option<&'a Path>,
}

impl Index {
    /// Returns the target of a new link from one file to another, such as
    /// `../img/a%20b.png`.
    ///
    /// Use it for a dropped image, or after the user chose a file. For
    /// [`LinkKind::Wiki`], the result is the shortest name that finds the file.
    pub fn link_target(&self, from: &Path, to: &Path, kind: LinkKind) -> String {
        if kind == LinkKind::Wiki {
            self.wiki_target(from, to, false, false)
        } else {
            self.path_target(from, to, &Notation::default())
        }
    }

    /// Returns the new text for the target of a link, which referred to `old` and must
    /// refer to `new`. The notation, the query, and the fragment stay the same.
    pub(super) fn redirected(
        &self,
        from: &Path,
        text: &str,
        link: &PageLink,
        old: Option<&Path>,
        new: &Path,
    ) -> String {
        let (path, suffix) = split_suffix(text, link);
        if link.kind == LinkKind::Wiki {
            let has_extension = FileKind::of(Path::new(&path)) == FileKind::Markdown;
            let target = self.wiki_target(from, new, path.contains('/'), has_extension);
            return target + &suffix;
        }
        let target = decode(&path);
        let bases = self.bases(from, &target);
        let base = bases
            .iter()
            .find(|base| old.is_some_and(|old| is_same_path(&joined(base, &target), old)))
            .or(bases.first());
        let notation = Notation {
            is_bracketed: text[..link.destination.start].ends_with('<'),
            escapes_unicode: path.is_ascii() && !target.is_ascii(),
            is_html: link.is_html,
            has_dot: path.starts_with("./"),
            base: base.copied().filter(|_| target.starts_with('/')),
        };
        let slash = if path.ends_with('/') { "/" } else { "" };
        self.path_target(from, new, &notation) + slash + &suffix
    }

    fn path_target(&self, from: &Path, to: &Path, notation: &Notation<'_>) -> String {
        let rooted = notation
            .base
            .and_then(|base| to.strip_prefix(base).ok())
            .map(|path| format!("/{}", composed(path)));
        let target = rooted.unwrap_or_else(|| {
            let target = relative(from.parent().unwrap_or(from), to);
            let has_parent = target.starts_with("..");
            // A colon in the first name would end the scheme of a URL.
            if (notation.has_dot && !has_parent) || url::scheme(&target).is_some() {
                format!("./{target}")
            } else {
                target
            }
        });
        encode(&target, |character| {
            let is_special = matches!(character, '%' | '#' | '?' | '<' | '>' | '\\');
            let ends_target = matches!(character, ' ' | '(' | ')' | '[' | ']' | '`' | '|' | '"');
            is_special
                || character.is_control()
                || (ends_target && !notation.is_bracketed)
                // In HTML, `&copy` is a sign, and an apostrophe can end the attribute.
                || (notation.is_html && matches!(character, '&' | '\'' | '='))
                || (notation.escapes_unicode && !character.is_ascii())
        })
    }

    /// Returns the name of a page, with its folders when `has_folder` is true or when
    /// another page has the same name.
    fn wiki_target(&self, from: &Path, to: &Path, has_folder: bool, has_extension: bool) -> String {
        let omits_extension = !has_extension
            && to
                .extension()
                .is_some_and(|extension| extension == WIKI_EXTENSION);
        let path = to.strip_prefix(self.root()).unwrap_or(to);
        let path = if omits_extension {
            path.with_extension("")
        } else {
            path.to_owned()
        };
        let name = composed(Path::new(path.file_name().unwrap_or_default()));
        let is_enough = || {
            let found = self.resolve(from, LinkKind::Wiki, &name);
            matches!(found, Destination::File { path, .. } if is_same_path(&path, to))
        };
        if !has_folder && is_enough() {
            name
        } else {
            composed(&path)
        }
    }
}

/// Splits the text of a target before the `?` or the `#`.
fn split_suffix(text: &str, link: &PageLink) -> (String, String) {
    let source = &text[link.destination.clone()];
    // The text can contain the escapes of Markdown or HTML, such as `\#` and `&#35;`.
    let has_escapes = source.contains(['\\', '&']) && source != link.target;
    let source = if has_escapes { &link.target } else { source };
    let is_sign = |character| character == '#' || (character == '?' && link.kind != LinkKind::Wiki);
    let (path, suffix) = source.split_at(source.find(is_sign).unwrap_or(source.len()));
    let suffix = if has_escapes && link.is_html {
        html::escaped(suffix)
    } else if has_escapes {
        encode(suffix, |character| " ()<>\\".contains(character))
    } else {
        suffix.to_owned()
    };
    (path.to_owned(), suffix)
}

/// Returns the path from a folder to a file, with slashes.
fn relative(folder: &Path, to: &Path) -> String {
    let mut folder = folder.components().peekable();
    let mut to = to.components().peekable();
    while let (Some(first), Some(second)) = (folder.peek(), to.peek())
        && is_same_path(Path::new(first), Path::new(second))
    {
        folder.next();
        to.next();
    }
    let path = folder
        .map(|_| Component::ParentDir)
        .chain(to)
        .collect::<std::path::PathBuf>();
    if path.as_os_str().is_empty() {
        ".".to_owned()
    } else {
        composed(&path)
    }
}

/// Returns a path in the form of the characters that keyboards and Git use.
fn composed(path: &Path) -> String {
    path.to_string_lossy().nfc().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::Folder;

    #[test]
    fn writes_a_target_that_refers_to_the_file() {
        let names = [
            "plain.md",
            "docs/a b (1).md",
            "docs/50%.md",
            "docs/x#y?.md",
            "docs/a:b.md",
            "docs/手引き.md",
            "docs/手引き/カ\u{3099}イト\u{3099}.md",
            "docs/[a]|`b`.md",
            "docs/sub/plain.md",
        ];
        let folder = Folder::new(&names.map(|name| (name, "")));
        let index = folder.open().index();
        for from in names {
            for to in names {
                let (from, to) = (folder.path(from), folder.path(to));
                let target = index.link_target(&from, &to, LinkKind::Inline);
                let text = format!("[x]({target}) | y");
                let markdown = crate::markdown::Markdown::parse(&text);
                let page = super::super::Page::new(&from, &text, &markdown);
                assert_eq!(page.links.len(), 1, "{text}");
                let found = index.resolve(&from, LinkKind::Inline, &page.links[0].target);
                let expected = Destination::File {
                    path: to,
                    anchor: None,
                };
                assert_eq!(found, expected, "{text}");
            }
        }
    }

    #[test]
    fn writes_short_targets() {
        let folder = Folder::new(&[
            ("a.md", ""),
            ("docs/b.md", ""),
            ("docs/a.md", ""),
            ("docs/ガイド.md", ""),
            ("img/x.png", ""),
        ]);
        let index = folder.open().index();
        let target = |from: &str, to: &str, kind| {
            index.link_target(&folder.path(from), &folder.path(to), kind)
        };
        assert_eq!(target("a.md", "docs/b.md", LinkKind::Inline), "docs/b.md");
        assert_eq!(
            target("docs/b.md", "img/x.png", LinkKind::Inline),
            "../img/x.png"
        );
        assert_eq!(
            target("docs/b.md", "docs/ガイド.md", LinkKind::Inline),
            "ガイド.md"
        );
        assert_eq!(target("a.md", "docs/b.md", LinkKind::Wiki), "b");
        assert_eq!(target("a.md", "docs/a.md", LinkKind::Wiki), "docs/a");
        assert_eq!(target("docs/b.md", "docs/a.md", LinkKind::Wiki), "a");
        assert_eq!(target("a.md", "img/x.png", LinkKind::Wiki), "x.png");
    }
}

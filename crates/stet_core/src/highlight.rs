//! Colors for code blocks.
//!
//! A small lexer finds comments, strings, numbers, and names from a table for each
//! language. It does not parse the code, so it needs no grammar files and it accepts
//! incomplete code.

mod language;

use std::ops::Range;

use self::language::{Delimited, Keys, Language, Syntax};
use crate::markdown::{Block, BlockKind};

/// The kind of a part of the code. The parts without a kind have the color of the
/// text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A comment.
    Comment,
    /// A string or a character.
    String,
    /// A number.
    Number,
    /// A word with a meaning in the language, such as `if` or `true`.
    Keyword,
    /// A name that starts with a capital letter, or the name of a section.
    Type,
    /// The name of a called function or of a macro.
    Function,
    /// The key of a setting, or the attribute of a tag.
    Property,
    /// A variable with a sign, such as `$HOME`.
    Variable,
    /// An annotation such as `#[test]` or `@Override`.
    Annotation,
    /// The name of an HTML or XML tag.
    Tag,
    /// An added line of a difference.
    Inserted,
    /// A removed line of a difference.
    Deleted,
}

/// A part of the code with one kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// The bytes, relative to the start of the block.
    pub range: Range<usize>,
    /// The kind.
    pub kind: TokenKind,
}

/// Returns the tokens of a code block or of front matter, in the order of the text.
///
/// The result is empty for the other blocks, and for an unknown language. The
/// result depends only on the block, so the UI can keep it until the block changes.
pub fn highlight(block: &Block) -> Vec<Token> {
    let (name, lines) = match &block.kind {
        BlockKind::Code(code) => (code.language.as_deref(), code.lines.clone()),
        BlockKind::FrontMatter => {
            let mut lines = block.lines();
            lines.retain(|line| !block.is_mark_line(line));
            (Some("yaml"), lines)
        }
        _ => return Vec::new(),
    };
    let Some(language) = name.and_then(Language::named) else {
        return Vec::new();
    };
    let mut lexer = Lexer {
        language,
        open: None,
        is_in_tag: false,
        tokens: Vec::new(),
        text: "",
        start: 0,
        position: 0,
    };
    for line in lines {
        lexer.text = &block.source[line.clone()];
        lexer.start = line.start;
        lexer.position = 0;
        lexer.read_line();
    }
    lexer.tokens
}

struct Lexer<'a> {
    language: &'static Language,
    /// The comment or the string that continues from the line before.
    open: Option<&'static Delimited>,
    /// Whether the position is between `<` and `>`.
    is_in_tag: bool,
    tokens: Vec<Token>,
    /// The current line.
    text: &'a str,
    /// The position of the line in the block.
    start: usize,
    /// The position in the line.
    position: usize,
}

impl<'a> Lexer<'a> {
    fn read_line(&mut self) {
        if self.language.syntax == Syntax::Difference {
            return self.read_difference();
        }
        if let Some(delimited) = self.open.take() {
            self.read_delimited(delimited, 0);
        } else {
            self.read_key();
        }
        while let Some(character) = self.rest().chars().next() {
            self.read_token(character);
        }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.position..]
    }

    /// Adds the next bytes with a kind.
    fn push(&mut self, length: usize, kind: TokenKind) {
        let start = self.start + self.position;
        if length > 0 {
            self.tokens.push(Token {
                range: start..start + length,
                kind,
            });
        }
        self.position += length;
    }

    fn read_difference(&mut self) {
        let kind = match self.text {
            line if line.starts_with("+++") || line.starts_with("---") => TokenKind::Comment,
            line if line.starts_with('+') => TokenKind::Inserted,
            line if line.starts_with('-') => TokenKind::Deleted,
            line if line.starts_with("@@") => TokenKind::Keyword,
            line if line.starts_with("diff ") || line.starts_with("index ") => TokenKind::Comment,
            _ => return,
        };
        self.push(self.text.len(), kind);
    }

    /// Reads the key at the start of a line of a settings file.
    fn read_key(&mut self) {
        let Some(Keys { sign, needs_space }) = self.language.keys else {
            return;
        };
        let line = self.text;
        let is_before_key = |character: char| character.is_whitespace() || character == '-';
        let start = line.len() - line.trim_start_matches(is_before_key).len();
        if line[start..].starts_with('[') && sign == '=' {
            self.position = start;
            let end = line[start..]
                .find(']')
                .map_or(line.len() - start, |end| end + 1);
            return self.push(end, TokenKind::Type);
        }
        let Some(length) = line[start..].find(sign) else {
            return;
        };
        let key = line[start..start + length].trim_end();
        let after = &line[start + length + sign.len_utf8()..];
        let has_space = !needs_space || after.is_empty() || after.starts_with(' ');
        let is_name = |character: char| {
            character.is_alphanumeric()
                || matches!(character, '_' | '-' | '.' | '/' | '"' | '\'' | ' ')
        };
        if has_space && !key.is_empty() && key.chars().all(is_name) {
            self.position = start;
            self.push(key.len(), TokenKind::Property);
        }
    }

    fn read_token(&mut self, character: char) {
        if self.read_comment() || self.read_quoted() {
            return;
        }
        if self.language.syntax == Syntax::Markup {
            return self.read_markup(character);
        }
        let is_word = |character: char| character.is_alphanumeric() || character == '_';
        let length_of = |text: &str, accepts: &dyn Fn(char) -> bool| {
            text.find(|character| !accepts(character))
                .unwrap_or(text.len())
        };
        if character.is_ascii_digit() {
            let is_number = |character: char| is_word(character) || character == '.';
            let length = length_of(self.rest(), &is_number);
            // The dots of `0..10` are not part of the number.
            let length = self.rest()[..length].find("..").unwrap_or(length);
            return self.push(length, TokenKind::Number);
        }
        if is_word(character) {
            let length = length_of(self.rest(), &is_word);
            let (word, after) = self.rest().split_at(length);
            let kind = self.language.kind_of(word, after);
            return match kind {
                Some(kind) => self.push(length, kind),
                None => self.position += length,
            };
        }
        let sign_kind = match character {
            '$' if self.language.has_variables => Some(TokenKind::Variable),
            '@' if self.language.has_annotations => Some(TokenKind::Annotation),
            _ => None,
        };
        let after = &self.rest()[character.len_utf8()..];
        let name = length_of(after, &is_word);
        match sign_kind {
            Some(kind) if name > 0 => self.push(character.len_utf8() + name, kind),
            _ => self.position += character.len_utf8(),
        }
    }

    fn read_comment(&mut self) -> bool {
        let rest = self.rest();
        let is_after_space = self.text[..self.position]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let is_comment = self.language.line_comments.iter().any(|sign| {
            // In a shell, `$#` and `a#b` are not comments.
            rest.starts_with(sign) && (*sign != "#" || is_after_space)
        });
        if is_comment {
            self.push(rest.len(), TokenKind::Comment);
        }
        is_comment
    }

    fn read_quoted(&mut self) -> bool {
        let rest = self.rest();
        let found = self.language.delimited.iter().find(|delimited| {
            // The text of an HTML element can contain an apostrophe.
            let is_allowed = self.language.syntax != Syntax::Markup
                || self.is_in_tag
                || delimited.kind == TokenKind::Comment;
            is_allowed && delimited.starts(rest)
        });
        if let Some(delimited) = found {
            self.read_delimited(delimited, delimited.open.len());
        }
        found.is_some()
    }

    /// Reads a comment or a string up to its end. `opening` is the length of the
    /// opening sign in this line.
    fn read_delimited(&mut self, delimited: &'static Delimited, opening: usize) {
        let rest = self.rest();
        let end = delimited.end(&rest[opening..]).map(|end| opening + end);
        let length = end.unwrap_or(rest.len());
        if end.is_none() && delimited.is_multiline {
            self.open = Some(delimited);
        }
        let after = rest[length..].trim_start();
        let is_key = self.language.has_quoted_keys && after.starts_with(':');
        let kind = if is_key {
            TokenKind::Property
        } else {
            delimited.kind
        };
        self.push(length, kind);
    }

    fn read_markup(&mut self, character: char) {
        let is_name = |character: char| {
            character.is_alphanumeric() || matches!(character, '-' | '_' | ':' | '.' | '@')
        };
        let length_of = |text: &str| {
            text.find(|character| !is_name(character))
                .unwrap_or(text.len())
        };
        match character {
            '<' => {
                self.is_in_tag = true;
                self.position += 1;
                if self.rest().starts_with(['/', '!', '?']) {
                    self.position += 1;
                }
                self.push(length_of(self.rest()), TokenKind::Tag);
            }
            '>' => {
                self.is_in_tag = false;
                self.position += 1;
            }
            _ if self.is_in_tag && is_name(character) => {
                self.push(length_of(self.rest()), TokenKind::Property);
            }
            _ => self.position += character.len_utf8(),
        }
    }
}

#[cfg(test)]
mod tests {
    use TokenKind::{
        Annotation, Comment, Deleted, Function, Inserted, Keyword, Number, Property, String, Tag,
        Type, Variable,
    };

    use super::*;
    use crate::markdown::Markdown;

    /// Returns the kinds and the texts of the tokens of the first block.
    fn tokens(text: &str) -> Vec<(TokenKind, std::string::String)> {
        let markdown = Markdown::parse(text);
        let block = &markdown.blocks()[0];
        highlight(block)
            .into_iter()
            .map(|token| (token.kind, block.source[token.range].to_owned()))
            .collect()
    }

    fn check(language: &str, code: &str, expected: &[(TokenKind, &str)]) {
        let found = tokens(&format!("```{language}\n{code}\n```"));
        let expected = expected
            .iter()
            .map(|(kind, text)| (*kind, (*text).to_owned()))
            .collect::<Vec<_>>();
        assert_eq!(found, expected, "{language}: {code}");
    }

    #[test]
    fn rust() {
        check(
            "rust",
            "#[test]\nfn a<'a>(b: &'a Path) { c!(\"d\\\"\", 'e', 1.5, 0..10); } // f",
            &[
                (Annotation, "#[test]"),
                (Keyword, "fn"),
                (Type, "Path"),
                (Function, "c"),
                (String, "\"d\\\"\""),
                (String, "'e'"),
                (Number, "1.5"),
                (Number, "0"),
                (Number, "10"),
                (Comment, "// f"),
            ],
        );
    }

    #[test]
    fn a_comment_can_have_several_lines() {
        check(
            "js",
            "a /* b\n\nc */ return `d\ne`",
            &[
                (Comment, "/* b"),
                (Comment, "c */"),
                (Keyword, "return"),
                (String, "`d"),
                (String, "e`"),
            ],
        );
        // A string of one line ends with the line.
        check("go", "\"a\nb", &[(String, "\"a")]);
    }

    #[test]
    fn python_and_shell() {
        check(
            "py",
            "@cache\ndef f(x): '''a\nb''' # c",
            &[
                (Annotation, "@cache"),
                (Keyword, "def"),
                (Function, "f"),
                (String, "'''a"),
                (String, "b'''"),
                (Comment, "# c"),
            ],
        );
        check(
            "bash",
            "if [ $# -eq \"$HOME\" ]; then echo $USER # a",
            &[
                (Keyword, "if"),
                (String, "\"$HOME\""),
                (Keyword, "then"),
                (Keyword, "echo"),
                (Variable, "$USER"),
                (Comment, "# a"),
            ],
        );
    }

    #[test]
    fn settings() {
        check(
            "json",
            "{\"a\": \"b:\", \"c\" : [1, true]}",
            &[
                (Property, "\"a\""),
                (String, "\"b:\""),
                (Property, "\"c\""),
                (Number, "1"),
                (Keyword, "true"),
            ],
        );
        check(
            "yaml",
            "a-b:\n  - c: http://d # e\n  - \"f\": true",
            &[
                (Property, "a-b"),
                (Property, "c"),
                (Comment, "# e"),
                (Property, "\"f\""),
                (Keyword, "true"),
            ],
        );
        check(
            "toml",
            "[a.b]\nc = 'd' # e",
            &[
                (Type, "[a.b]"),
                (Property, "c"),
                (String, "'d'"),
                (Comment, "# e"),
            ],
        );
    }

    #[test]
    fn sql_ignores_the_case() {
        check(
            "SQL",
            "select a from b where c = 'd' -- e",
            &[
                (Keyword, "select"),
                (Keyword, "from"),
                (Keyword, "where"),
                (String, "'d'"),
                (Comment, "-- e"),
            ],
        );
    }

    #[test]
    fn markup_and_differences() {
        check(
            "html",
            "<!-- a --><a href=\"b\">it's</a>",
            &[
                (Comment, "<!-- a -->"),
                (Tag, "a"),
                (Property, "href"),
                (String, "\"b\""),
                (Tag, "a"),
            ],
        );
        check(
            "diff",
            "--- a\n@@ -1 +1 @@\n-b\n+c\n d",
            &[
                (Comment, "--- a"),
                (Keyword, "@@ -1 +1 @@"),
                (Deleted, "-b"),
                (Inserted, "+c"),
            ],
        );
    }

    #[test]
    fn reads_the_language_from_the_first_line() {
        for name in ["rust,ignore", "Rust", "rs{1,3}", "rust"] {
            check(name, "fn", &[(Keyword, "fn")]);
        }
        check("unknown", "fn", &[]);
        assert_eq!(tokens("    fn"), []);
        assert_eq!(tokens("fn"), []);
    }

    #[test]
    fn a_code_block_can_be_inside_a_list() {
        assert_eq!(
            tokens("- ```rust\n  /* a\n  b */ fn"),
            [
                (Comment, "/* a".to_owned()),
                (Comment, "b */".to_owned()),
                (Keyword, "fn".to_owned())
            ]
        );
    }

    #[test]
    fn front_matter_is_yaml() {
        assert_eq!(
            tokens("---\ntitle: 日本\n---\n"),
            [(Property, "title".to_owned())]
        );
    }
}

//! The words and the signs of each language.

use super::TokenKind;

/// The family of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Syntax {
    /// Words, strings, and comments.
    Words,
    /// Tags with attributes.
    Markup,
    /// The output of `diff`.
    Difference,
}

/// Text between two signs.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Delimited {
    pub(super) open: &'static str,
    close: &'static str,
    /// Whether a backslash hides the closing sign.
    has_escapes: bool,
    pub(super) is_multiline: bool,
    /// Whether the text has one character. Rust uses the same sign for a lifetime.
    is_character: bool,
    pub(super) kind: TokenKind,
}

/// The notation of the keys in a settings file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Keys {
    /// The sign after the key.
    pub(super) sign: char,
    /// Whether a space must follow the sign.
    pub(super) needs_space: bool,
}

/// A language that the lexer knows.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Language {
    /// The names after a code fence, in lowercase.
    names: &'static [&'static str],
    pub(super) syntax: Syntax,
    pub(super) line_comments: &'static [&'static str],
    /// A longer opening sign comes before a shorter one with the same start.
    pub(super) delimited: &'static [Delimited],
    /// The keywords, with a space between them.
    keywords: &'static str,
    ignores_case: bool,
    /// Whether a capital letter marks a type, and a parenthesis marks a call.
    has_names: bool,
    /// Whether `$name` is a variable.
    pub(super) has_variables: bool,
    /// Whether `@name` is an annotation.
    pub(super) has_annotations: bool,
    pub(super) keys: Option<Keys>,
    /// Whether a string before `:` is a key.
    pub(super) has_quoted_keys: bool,
}

impl Delimited {
    /// Returns whether the text starts with the opening sign.
    pub(super) fn starts(&self, text: &str) -> bool {
        let Some(rest) = text.strip_prefix(self.open) else {
            return false;
        };
        if !self.is_character {
            return true;
        }
        let mut characters = rest.chars();
        characters.next() == Some('\\') || characters.next() == Some('\'')
    }

    /// Returns the position after the closing sign.
    pub(super) fn end(&self, text: &str) -> Option<usize> {
        let mut position = 0;
        while let Some(character) = text[position..].chars().next() {
            if self.has_escapes && character == '\\' {
                let escaped = text[position + 1..].chars().next();
                position += 1 + escaped.map_or(0, char::len_utf8);
            } else if text[position..].starts_with(self.close) {
                return Some(position + self.close.len());
            } else {
                position += character.len_utf8();
            }
        }
        None
    }
}

impl Language {
    /// Finds a language by the first word after a code fence, such as `rust` or
    /// `rust,ignore`.
    pub(super) fn named(name: &str) -> Option<&'static Self> {
        let is_name = |character: char| character.is_alphanumeric() || "+#-_".contains(character);
        let end = name
            .find(|character| !is_name(character))
            .unwrap_or(name.len());
        let name = name[..end].to_lowercase();
        LANGUAGES
            .iter()
            .find(|language| language.names.contains(&name.as_str()))
    }

    /// Returns the kind of a word. `after` is the text after the word.
    pub(super) fn kind_of(&self, word: &str, after: &str) -> Option<TokenKind> {
        let is_keyword = self.keywords.split_whitespace().any(|keyword| {
            if self.ignores_case {
                keyword.eq_ignore_ascii_case(word)
            } else {
                keyword == word
            }
        });
        if is_keyword {
            Some(TokenKind::Keyword)
        } else if !self.has_names {
            None
        } else if after.starts_with('(') || after.starts_with("!(") {
            Some(TokenKind::Function)
        } else if word.starts_with(char::is_uppercase) {
            Some(TokenKind::Type)
        } else {
            None
        }
    }
}

const fn string(open: &'static str, close: &'static str, is_multiline: bool) -> Delimited {
    Delimited {
        open,
        close,
        has_escapes: true,
        is_multiline,
        is_character: false,
        kind: TokenKind::String,
    }
}

/// A string where the backslash has no special meaning.
const fn raw_string(open: &'static str, close: &'static str, is_multiline: bool) -> Delimited {
    Delimited {
        has_escapes: false,
        ..string(open, close, is_multiline)
    }
}

const fn comment(open: &'static str, close: &'static str) -> Delimited {
    Delimited {
        kind: TokenKind::Comment,
        ..raw_string(open, close, true)
    }
}

const DOUBLE: Delimited = string("\"", "\"", false);
const SINGLE: Delimited = string("'", "'", false);
const BACKTICK: Delimited = string("`", "`", true);
const C_COMMENT: Delimited = comment("/*", "*/");

/// The properties of most languages with braces.
const WORDS: Language = Language {
    names: &[],
    syntax: Syntax::Words,
    line_comments: &["//"],
    delimited: &[C_COMMENT, DOUBLE, SINGLE],
    keywords: "",
    ignores_case: false,
    has_names: true,
    has_variables: false,
    has_annotations: false,
    keys: None,
    has_quoted_keys: false,
};

/// The properties of most languages with settings.
const SETTINGS: Language = Language {
    line_comments: &["#"],
    delimited: &[DOUBLE, SINGLE],
    keywords: "true false null yes no on off",
    has_names: false,
    ..WORDS
};

const LANGUAGES: &[Language] = &[
    Language {
        names: &["rust", "rs"],
        delimited: &[
            C_COMMENT,
            raw_string("r#\"", "\"#", true),
            raw_string("r\"", "\"", true),
            string("\"", "\"", true),
            Delimited {
                is_character: true,
                ..SINGLE
            },
            Delimited {
                kind: TokenKind::Annotation,
                ..raw_string("#[", "]", false)
            },
            Delimited {
                kind: TokenKind::Annotation,
                ..raw_string("#![", "]", false)
            },
        ],
        keywords: "as async await break const continue crate dyn else enum extern false fn for if \
                   impl in let loop match mod move mut pub ref return self Self static struct \
                   super trait true type unsafe use where while",
        ..WORDS
    },
    Language {
        names: &["go", "golang"],
        delimited: &[C_COMMENT, DOUBLE, SINGLE, raw_string("`", "`", true)],
        keywords: "break case chan const continue default defer else fallthrough false for func go \
                   goto if import interface iota map nil package range return select struct switch \
                   true type var",
        ..WORDS
    },
    Language {
        names: &[
            "javascript",
            "js",
            "jsx",
            "mjs",
            "typescript",
            "ts",
            "tsx",
            "json5",
        ],
        delimited: &[C_COMMENT, DOUBLE, SINGLE, BACKTICK],
        keywords: "abstract any as async await boolean break case catch class const continue \
                   declare default delete do else enum export extends false finally for from \
                   function get if implements import in instanceof interface keyof let namespace \
                   never new null number of private protected public readonly return satisfies set \
                   static string super switch this throw true try type typeof undefined unknown \
                   var void while with yield",
        has_annotations: true,
        ..WORDS
    },
    Language {
        names: &["python", "py", "python3", "starlark", "bzl"],
        line_comments: &["#"],
        delimited: &[
            string("\"\"\"", "\"\"\"", true),
            string("'''", "'''", true),
            DOUBLE,
            SINGLE,
        ],
        keywords: "False None True and as assert async await break case class continue def del \
                   elif else except finally for from global if import in is lambda match nonlocal \
                   not or pass raise return self try while with yield",
        has_annotations: true,
        ..WORDS
    },
    Language {
        names: &["ruby", "rb"],
        line_comments: &["#"],
        delimited: &[DOUBLE, SINGLE, BACKTICK],
        keywords: "BEGIN END alias and begin break case class def defined do else elsif end ensure \
                   extend false for if in include module next nil not or private protected public \
                   raise redo require rescue retry return self super then true undef unless until \
                   when while yield",
        has_annotations: true,
        ..WORDS
    },
    Language {
        names: &["java", "groovy", "gradle"],
        delimited: &[C_COMMENT, string("\"\"\"", "\"\"\"", true), DOUBLE, SINGLE],
        keywords: "abstract assert boolean break byte case catch char class const continue def \
                   default do double else enum extends false final finally float for if implements \
                   import instanceof int interface long native new null package permits private \
                   protected public record return sealed short static super switch synchronized \
                   this throw throws transient true try var void volatile while yield",
        has_annotations: true,
        ..WORDS
    },
    Language {
        names: &["kotlin", "kt", "kts", "scala"],
        delimited: &[
            C_COMMENT,
            raw_string("\"\"\"", "\"\"\"", true),
            DOUBLE,
            SINGLE,
        ],
        keywords: "abstract actual annotation as break by case catch class companion const \
                   constructor continue data def do else enum expect extends extension false final \
                   finally for fun given if implicit import in infix init inline inner interface \
                   internal is lateinit lazy match new null object open operator out override \
                   package private protected public reified return sealed super suspend this throw \
                   trait true try type typealias val var when where while with yield",
        has_annotations: true,
        ..WORDS
    },
    Language {
        names: &["swift"],
        delimited: &[C_COMMENT, string("\"\"\"", "\"\"\"", true), DOUBLE],
        keywords: "Any Self actor as associatedtype async await break case catch class continue \
                   default defer deinit do else enum extension fallthrough false fileprivate final \
                   for func get guard if import in init inout internal is lazy let mutating nil \
                   nonisolated open operator override private protocol public repeat rethrows \
                   return self set some static struct subscript super switch throw throws true try \
                   typealias unowned var weak where while",
        has_annotations: true,
        ..WORDS
    },
    Language {
        names: &[
            "c",
            "h",
            "cpp",
            "c++",
            "cc",
            "cxx",
            "hpp",
            "objc",
            "objective-c",
            "metal",
            "glsl",
        ],
        keywords: "auto bool break case catch char class const constexpr continue default delete do \
                   double else enum explicit extern false final float for friend goto if include \
                   inline int long mutable namespace new noexcept nullptr operator override private \
                   protected public register return short signed sizeof static struct switch \
                   template this throw true try typedef typename union unsigned using virtual void \
                   volatile while NULL define ifdef ifndef endif pragma",
        ..WORDS
    },
    Language {
        names: &["csharp", "c#", "cs"],
        delimited: &[
            C_COMMENT,
            string("\"\"\"", "\"\"\"", true),
            raw_string("@\"", "\"", true),
            DOUBLE,
            SINGLE,
        ],
        keywords: "abstract as async await base bool break byte case catch char class const \
                   continue decimal default delegate do double else enum event explicit false \
                   finally float for foreach get if in init int interface internal is lock long \
                   namespace new null object operator out override params private protected public \
                   readonly record ref return sealed set short static string struct switch this \
                   throw true try typeof uint using var virtual void when where while with yield",
        ..WORDS
    },
    Language {
        names: &["php"],
        line_comments: &["//", "#"],
        keywords: "abstract and array as break case catch class clone const continue declare \
                   default do echo else elseif empty enum extends false final finally fn for \
                   foreach function global if implements include instanceof interface isset match \
                   namespace new null or private protected public readonly require require_once \
                   return static switch throw trait true try unset use var while yield",
        has_variables: true,
        ..WORDS
    },
    Language {
        names: &[
            "shell",
            "sh",
            "bash",
            "zsh",
            "fish",
            "console",
            "shellsession",
            "shell-session",
        ],
        line_comments: &["#"],
        delimited: &[string("\"", "\"", true), raw_string("'", "'", true)],
        keywords: "alias break case cd continue do done echo elif else esac eval exec exit export \
                   fi for function if in local read readonly return set shift source then trap \
                   unset until while",
        has_names: false,
        has_variables: true,
        ..WORDS
    },
    Language {
        names: &[
            "sql",
            "mysql",
            "postgresql",
            "postgres",
            "plsql",
            "tsql",
            "sqlite",
        ],
        line_comments: &["--"],
        delimited: &[C_COMMENT, SINGLE, DOUBLE, BACKTICK],
        keywords: "add all alter and any as asc begin between by cascade case check column commit \
                   constraint create cross database default delete desc distinct drop else end \
                   exists explain false foreign from full group having if in index inner insert \
                   into is join key left like limit not null offset on or order outer partition \
                   primary references replace returning right rollback select set table then \
                   transaction true truncate union unique update using values view when where with",
        ignores_case: true,
        ..WORDS
    },
    Language {
        names: &["json", "jsonc", "jsonl"],
        line_comments: &["//"],
        delimited: &[C_COMMENT, DOUBLE],
        keywords: "true false null",
        has_quoted_keys: true,
        ..SETTINGS
    },
    Language {
        names: &["yaml", "yml"],
        keys: Some(Keys {
            sign: ':',
            needs_space: true,
        }),
        ..SETTINGS
    },
    Language {
        names: &[
            "toml",
            "ini",
            "properties",
            "conf",
            "editorconfig",
            "gitconfig",
        ],
        line_comments: &["#", ";"],
        delimited: &[
            string("\"\"\"", "\"\"\"", true),
            raw_string("'''", "'''", true),
            DOUBLE,
            raw_string("'", "'", false),
        ],
        keys: Some(Keys {
            sign: '=',
            needs_space: false,
        }),
        ..SETTINGS
    },
    Language {
        names: &["css", "scss", "less"],
        delimited: &[C_COMMENT, DOUBLE, SINGLE],
        line_comments: &[],
        keywords: "auto block flex grid hidden important inherit initial none unset",
        has_annotations: true,
        keys: Some(Keys {
            sign: ':',
            needs_space: true,
        }),
        ..SETTINGS
    },
    Language {
        names: &["hcl", "terraform", "tf"],
        line_comments: &["#", "//"],
        delimited: &[C_COMMENT, DOUBLE],
        keywords: "data false for for_each if in locals module null output provider resource \
                   terraform true variable",
        ..WORDS
    },
    Language {
        names: &["dockerfile", "docker", "containerfile"],
        keywords: "add arg as cmd copy entrypoint env expose from healthcheck label onbuild run \
                   shell stopsignal user volume workdir",
        ignores_case: true,
        has_variables: true,
        ..SETTINGS
    },
    Language {
        names: &["makefile", "make", "just", "justfile"],
        keywords: "define else endef endif export ifdef ifeq ifndef ifneq include override",
        has_variables: true,
        ..SETTINGS
    },
    Language {
        names: &["lua"],
        line_comments: &["--"],
        delimited: &[
            comment("--[[", "]]"),
            raw_string("[[", "]]", true),
            DOUBLE,
            SINGLE,
        ],
        keywords: "and break do else elseif end false for function goto if in local nil not or \
                   repeat return then true until while",
        ..WORDS
    },
    Language {
        names: &["graphql", "gql"],
        line_comments: &["#"],
        delimited: &[string("\"\"\"", "\"\"\"", true), DOUBLE],
        keywords: "directive enum extend false fragment implements input interface mutation null on \
                   query scalar schema subscription true type union",
        has_variables: true,
        has_annotations: true,
        ..WORDS
    },
    Language {
        names: &["protobuf", "proto"],
        keywords: "bool bytes double enum extend false fixed32 fixed64 float import int32 int64 map \
                   message oneof option optional package public repeated reserved returns rpc \
                   service stream string syntax true uint32 uint64",
        ..WORDS
    },
    Language {
        names: &["html", "xml", "svg", "vue", "svelte", "plist", "xhtml"],
        syntax: Syntax::Markup,
        line_comments: &[],
        delimited: &[comment("<!--", "-->"), DOUBLE, SINGLE],
        ..WORDS
    },
    Language {
        names: &["diff", "patch"],
        syntax: Syntax::Difference,
        ..WORDS
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_belongs_to_one_language() {
        let mut names = LANGUAGES
            .iter()
            .flat_map(|language| language.names)
            .collect::<Vec<_>>();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(names.iter().all(|name| Language::named(name).is_some()));
    }
}

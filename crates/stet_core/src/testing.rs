//! Random documents for the tests of this crate.

/// Parts of the notation. Every combination is a valid document.
pub(crate) const PARTS: [&str; 52] = [
    "\n",
    "\n",
    "\n\n",
    "\r\n",
    "\r",
    " ",
    "  ",
    "    ",
    "\t",
    "a",
    "語",
    "b c",
    "- ",
    "* ",
    "+",
    "1. ",
    "10) ",
    "> ",
    ">",
    "> [!a]- ",
    "> [!TIP] ",
    "> [!語]\n",
    "# ",
    "###",
    "```",
    "~~~rust",
    "`",
    "``",
    "**",
    "*",
    "_",
    "~~",
    "[",
    "]",
    "](",
    ")",
    "[a]: b",
    "[^1]",
    "[^1]: ",
    "[[a|b]]",
    "![",
    "|",
    "|--|:-:|",
    "---",
    "===",
    "\\",
    "&amp;",
    "<b>",
    "<!--",
    "https://a.b/c_d ",
    "www.a.b",
    "- [ ] ",
];

/// The number of parts in a document.
const LENGTH: usize = 24;

/// Text for the inside of marks. The bar has a meaning in a wiki link and in a table.
const INNER_TEXT: [&str; 12] = [
    "|", "|", "|", "\\|", "語", "図.png", "😀", "é", "a", " ", "&amp;", "\n",
];

/// Marks that can contain other marks.
const MARKS: [(&str, &str); 14] = [
    ("[[", "]]"),
    ("[[", "]]"),
    ("![[", "]]"),
    ("![", "](図.png)"),
    ("![", "](<a b> \"語\")"),
    ("![", "]()"),
    ("![", "]"),
    ("[", "](a#語)"),
    ("[^", "]"),
    ("<https://a.b/", ">"),
    ("<b ", ">"),
    ("`", "`"),
    ("**", "**"),
    ("~", "~"),
];

/// The largest number of marks around a text.
const DEPTH: usize = 4;

/// A linear congruential generator. Each run has the same documents.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) const fn new() -> Self {
        Self(1)
    }

    /// Returns a number below `limit`.
    pub(crate) fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(self.0 >> 40).unwrap() % limit
    }

    pub(crate) fn part(&mut self) -> &'static str {
        PARTS[self.below(PARTS.len())]
    }

    /// Returns the parts of a document.
    pub(crate) fn document(&mut self) -> Vec<&'static str> {
        (0..LENGTH).map(|_| self.part()).collect()
    }

    /// Returns links, images, and other marks inside each other. Some of them have no
    /// end.
    pub(crate) fn nested_marks(&mut self) -> String {
        let mut text = String::new();
        self.push_marks(DEPTH, &mut text);
        text
    }

    fn push_marks(&mut self, depth: usize, text: &mut String) {
        for _ in 0..=self.below(3) {
            if depth == 0 || self.below(2) == 0 {
                text.push_str(INNER_TEXT[self.below(INNER_TEXT.len())]);
                continue;
            }
            let (start, end) = MARKS[self.below(MARKS.len())];
            text.push_str(start);
            self.push_marks(depth - 1, text);
            if self.below(8) > 0 {
                text.push_str(end);
            }
        }
    }

    /// Returns a document of one of the two kinds.
    pub(crate) fn text(&mut self) -> String {
        if self.below(2) == 0 {
            self.document().concat()
        } else {
            self.nested_marks()
        }
    }
}

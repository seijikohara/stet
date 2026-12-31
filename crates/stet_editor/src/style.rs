//! The colors, the fonts, and the sizes of the text.

use gpui_kit::{Hsla, Pixels, SharedString, px, rgb, rgba};
use stet_core::{highlight::TokenKind, markdown::Callout};

/// The colors and the sizes of the text.
///
/// Start from [`Style::light`] or [`Style::dark`], and replace the values that the app
/// has in its own theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// The color of the text.
    pub text: Hsla,
    /// The color of quotes, captions, and the marks of the notation.
    pub muted: Hsla,
    /// The color of links.
    pub link: Hsla,
    /// The color of thin lines.
    pub border: Hsla,
    /// The color behind the document. The editor does not paint it, but it draws the
    /// tick of a checkbox and the bar of commands with it.
    pub background: Hsla,
    /// The color behind code.
    pub code_background: Hsla,
    /// The color behind the selection.
    pub selection: Hsla,
    /// The color of the insertion point.
    pub caret: Hsla,
    /// The color of the lines below the findings of the review.
    pub mark: Hsla,
    /// The color behind the results of a search.
    pub search: Hsla,
    /// The color behind the current result of a search.
    pub current_search: Hsla,
    /// The colors of the callouts.
    pub callouts: CalloutColors,
    /// The colors of the parts of code.
    pub tokens: TokenColors,
    /// The font of the text.
    pub font: SharedString,
    /// The font of code. The characters must have the same width.
    pub code_font: SharedString,
    /// The size of the text of a paragraph.
    pub text_size: Pixels,
    /// The height of a line in relation to the size of the text.
    pub line_height: f32,
    /// The width of a line in characters of an English text.
    pub measure: usize,
}

/// The colors of the callouts.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the names are the words in the document")]
pub struct CalloutColors {
    pub note: Hsla,
    pub tip: Hsla,
    pub important: Hsla,
    pub warning: Hsla,
    pub caution: Hsla,
}

/// The colors of the parts of code. Several kinds share a color, because more colors
/// make code harder to read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TokenColors {
    /// Comments.
    pub comment: Hsla,
    /// Strings, and the added lines of a difference.
    pub string: Hsla,
    /// Numbers, variables, and annotations.
    pub number: Hsla,
    /// Words of the language, and the names of HTML tags.
    pub keyword: Hsla,
    /// The names of functions, of types, and of settings.
    pub name: Hsla,
    /// The removed lines of a difference.
    pub removed: Hsla,
}

impl Style {
    /// Returns the style for a light window.
    pub fn light() -> Self {
        Self {
            text: rgb(0x2B2A28).into(),
            muted: rgb(0x625E5A).into(),
            link: rgb(0x2A5C8F).into(),
            border: rgb(0xE3E1DF).into(),
            background: rgb(0xFFFFFF).into(),
            code_background: rgb(0xF6F5F4).into(),
            selection: rgba(0x2A5C_8F33).into(),
            caret: rgb(0xB92E21).into(),
            mark: rgb(0xD33A2C).into(),
            search: rgba(0xE0B5_5A55).into(),
            current_search: rgba(0xE0B5_5ACC).into(),
            callouts: CalloutColors {
                note: rgb(0x2A5C8F).into(),
                tip: rgb(0x21693C).into(),
                important: rgb(0x6A4C93).into(),
                warning: rgb(0x7A5600).into(),
                caution: rgb(0xB92E21).into(),
            },
            tokens: TokenColors {
                comment: rgb(0x6B6762).into(),
                string: rgb(0x21693C).into(),
                number: rgb(0x7A5600).into(),
                keyword: rgb(0x6A4C93).into(),
                name: rgb(0x2A5C8F).into(),
                removed: rgb(0xB92E21).into(),
            },
            ..Self::shared()
        }
    }

    /// Returns the style for a dark window.
    pub fn dark() -> Self {
        Self {
            text: rgb(0xEAE7E4).into(),
            muted: rgb(0xABA5A0).into(),
            link: rgb(0x92BBE6).into(),
            border: rgb(0x3A3735).into(),
            background: rgb(0x232120).into(),
            code_background: rgb(0x1D1B1A).into(),
            selection: rgba(0x92BB_E63D).into(),
            caret: rgb(0xF28376).into(),
            mark: rgb(0xF28376).into(),
            search: rgba(0xE0B5_5A33).into(),
            current_search: rgba(0xE0B5_5A73).into(),
            callouts: CalloutColors {
                note: rgb(0x92BBE6).into(),
                tip: rgb(0x84C79C).into(),
                important: rgb(0xC3A8E6).into(),
                warning: rgb(0xE0B55A).into(),
                caution: rgb(0xF28376).into(),
            },
            tokens: TokenColors {
                comment: rgb(0x9A948F).into(),
                string: rgb(0x84C79C).into(),
                number: rgb(0xE0B55A).into(),
                keyword: rgb(0xC3A8E6).into(),
                name: rgb(0x92BBE6).into(),
                removed: rgb(0xF28376).into(),
            },
            ..Self::shared()
        }
    }

    /// Returns the values that do not depend on the appearance.
    fn shared() -> Self {
        let none = Hsla::default();
        Self {
            text: none,
            muted: none,
            link: none,
            border: none,
            background: none,
            code_background: none,
            selection: none,
            caret: none,
            mark: none,
            search: none,
            current_search: none,
            callouts: CalloutColors {
                note: none,
                tip: none,
                important: none,
                warning: none,
                caution: none,
            },
            tokens: TokenColors {
                comment: none,
                string: none,
                number: none,
                keyword: none,
                name: none,
                removed: none,
            },
            font: ".SystemUIFont".into(),
            code_font: "Menlo".into(),
            text_size: px(16.),
            line_height: 1.7,
            measure: 72,
        }
    }

    pub(crate) fn callout(&self, callout: Callout) -> Hsla {
        match callout {
            Callout::Note => self.callouts.note,
            Callout::Tip => self.callouts.tip,
            Callout::Important => self.callouts.important,
            Callout::Warning => self.callouts.warning,
            Callout::Caution => self.callouts.caution,
            Callout::Other => self.muted,
        }
    }

    pub(crate) fn token(&self, kind: TokenKind) -> Hsla {
        match kind {
            TokenKind::Comment => self.tokens.comment,
            TokenKind::String | TokenKind::Inserted => self.tokens.string,
            TokenKind::Number | TokenKind::Variable | TokenKind::Annotation => self.tokens.number,
            TokenKind::Keyword | TokenKind::Tag => self.tokens.keyword,
            TokenKind::Type | TokenKind::Function | TokenKind::Property => self.tokens.name,
            TokenKind::Deleted => self.tokens.removed,
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::Rgba;

    use super::*;

    /// The contrast that WCAG 2.2 requires for text.
    const TEXT: f32 = 4.5;
    /// The contrast that WCAG 2.2 requires for graphical objects.
    const GRAPHICS: f32 = 3.;

    fn luminance(color: Hsla) -> f32 {
        let Rgba { r, g, b, .. } = color.into();
        let linear = |value: f32| {
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.212_6 * linear(r) + 0.715_2 * linear(g) + 0.072_2 * linear(b)
    }

    fn contrast(first: Hsla, second: Hsla) -> f32 {
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[test]
    fn every_color_is_readable() {
        for style in [Style::light(), Style::dark()] {
            let CalloutColors {
                note,
                tip,
                important,
                warning,
                caution,
            } = style.callouts;
            let TokenColors {
                comment,
                string,
                number,
                keyword,
                name,
                removed,
            } = style.tokens;
            let texts = [
                style.text,
                style.muted,
                style.link,
                note,
                tip,
                important,
                warning,
                caution,
                comment,
                string,
                number,
                keyword,
                name,
                removed,
            ];
            for text in texts {
                for surface in [style.background, style.code_background] {
                    let contrast = contrast(text, surface);
                    assert!(contrast >= TEXT, "{text:?} on {surface:?}: {contrast}");
                }
            }
            for graphic in [style.caret, style.mark] {
                assert!(contrast(graphic, style.background) >= GRAPHICS);
            }
            // The text must stay readable on the results of a search.
            for overlay in [style.search, style.current_search, style.selection] {
                let surface = style.background.blend(overlay);
                assert!(contrast(style.text, surface) >= TEXT, "{overlay:?}");
            }
        }
    }
}

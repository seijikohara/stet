//! The icons in a document.
//!
//! The icons are a part of the crate, so the app does not have to provide them.

use gpui_kit::{App, Bounds, Hsla, Pixels, TransformationMatrix, Window};
use stet_core::markdown::Callout;

/// The start of every icon. The shapes come from Lucide (ISC license).
macro_rules! svg {
    ($shapes:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" "#,
            r#"viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" "#,
            r#"stroke-linecap="round" stroke-linejoin="round">"#,
            $shapes,
            "</svg>"
        )
    };
}

/// A picture of one color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
    Check,
    ChevronRight,
    ChevronDown,
    Link,
}

impl From<Callout> for Icon {
    fn from(callout: Callout) -> Self {
        match callout {
            Callout::Note | Callout::Other => Self::Note,
            Callout::Tip => Self::Tip,
            Callout::Important => Self::Important,
            Callout::Warning => Self::Warning,
            Callout::Caution => Self::Caution,
        }
    }
}

impl Icon {
    const fn svg(self) -> (&'static str, &'static str) {
        match self {
            Self::Note => (
                "stet/note.svg",
                svg!(
                    r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#
                ),
            ),
            Self::Tip => (
                "stet/tip.svg",
                svg!(
                    r#"<path d="M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5"/><path d="M9 18h6"/><path d="M10 22h4"/>"#
                ),
            ),
            Self::Important => (
                "stet/important.svg",
                svg!(
                    r#"<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/><path d="M12 7v3"/><path d="M12 13h.01"/>"#
                ),
            ),
            Self::Warning => (
                "stet/warning.svg",
                svg!(
                    r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>"#
                ),
            ),
            Self::Caution => (
                "stet/caution.svg",
                svg!(
                    r#"<path d="M15.31 2a2 2 0 0 1 1.41.59l4.69 4.69A2 2 0 0 1 22 8.69v6.62a2 2 0 0 1-.59 1.41l-4.69 4.69a2 2 0 0 1-1.41.59H8.69a2 2 0 0 1-1.41-.59l-4.69-4.69A2 2 0 0 1 2 15.31V8.69a2 2 0 0 1 .59-1.41l4.69-4.69A2 2 0 0 1 8.69 2z"/><path d="M12 8v4"/><path d="M12 16h.01"/>"#
                ),
            ),
            Self::Check => (
                "stet/check.svg",
                svg!(r#"<path d="M20 6 9 17l-5-5" stroke-width="3.5"/>"#),
            ),
            Self::ChevronRight => (
                "stet/chevron-right.svg",
                svg!(r#"<path d="m9 18 6-6-6-6"/>"#),
            ),
            Self::ChevronDown => ("stet/chevron-down.svg", svg!(r#"<path d="m6 9 6 6 6-6"/>"#)),
            Self::Link => (
                "stet/link.svg",
                svg!(
                    r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#
                ),
            ),
        }
    }

    pub(crate) fn paint(self, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, cx: &App) {
        let (name, data) = self.svg();
        let unit = TransformationMatrix::unit();
        let data = Some(data.as_bytes());
        if let Err(error) = window.paint_svg(bounds, name.into(), data, unit, color, cx) {
            log::error!("Failed to paint the icon {name}: {error}");
        }
    }
}

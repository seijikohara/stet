//! Copies of a document in other formats.
//!
//! The functions return text, and the UI writes it to a file or to the clipboard.
//!
//! ```
//! use std::path::Path;
//!
//! use stet_core::{
//!     export::{self, HtmlOptions},
//!     library::Page,
//!     markdown::Markdown,
//! };
//!
//! let text = "# Title\n\nSome **bold** text.\n";
//! let markdown = Markdown::parse(text);
//! let page = Page::new(Path::new("a.md"), text, &markdown);
//!
//! let export = export::html_document(&page, &markdown, &HtmlOptions::default());
//! assert!(export.html.contains("<strong>bold</strong>"));
//! assert_eq!(export::html_fragment(&markdown, &(14..22)), "<strong>bold</strong>");
//! assert_eq!(export::plain_text(&markdown, &(0..text.len())), "Title\n\nSome bold text.");
//! ```

mod html;
mod image;
mod plain;

use std::{ops::Range, path::PathBuf};

pub use self::html::safe_url;
use crate::{
    library::Page,
    markdown::{Callout, Markdown},
};

/// The options of an HTML document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HtmlOptions {
    /// The place of the images.
    pub images: Images,
    /// Whether the HTML in the document becomes a part of the page. Otherwise, the
    /// reader sees its text. HTML can contain scripts, so the user must trust the
    /// document.
    pub allows_html: bool,
    /// Whether the page prevents scripts and all requests. The reader then sees only the
    /// images inside the page. The app prints such a page.
    pub is_offline: bool,
}

/// The place of the images of an HTML document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Images {
    /// The document refers to the same paths as the Markdown file. The images work when
    /// both files are in the same folder.
    #[default]
    Linked,
    /// The document contains the images. This choice reads the files, so call the
    /// function in the background.
    Embedded {
        /// The folder of the Markdown file.
        folder: PathBuf,
    },
}

/// An HTML document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlExport {
    /// The complete document.
    pub html: String,
    /// The targets of the images that [`Images::Embedded`] cannot embed. The document
    /// refers to them. Stet does not download images.
    pub linked_images: Vec<String>,
}

/// Returns an HTML page with the styles and a table of contents.
///
/// The page has colors for light and dark screens, and it contains no scripts. The page
/// omits HTML comments and front matter. A wiki link to another page becomes text,
/// because the other page is not a part of the export.
pub fn html_document(page: &Page, markdown: &Markdown, options: &HtmlOptions) -> HtmlExport {
    html::document(page, markdown, options)
}

/// Returns the HTML of a selection for the clipboard.
///
/// The result has no scripts, no styles, and no URL that can start a program. A part of
/// one paragraph has no paragraph around it, so that it fits into other text.
pub fn html_fragment(markdown: &Markdown, selection: &Range<usize>) -> String {
    html::fragment(markdown, selection)
}

/// Returns the text of a selection without the marks.
///
/// List items keep their bullet or their number, and the cells of a table have a tab
/// character between them.
pub fn plain_text(markdown: &Markdown, selection: &Range<usize>) -> String {
    plain::text(markdown, selection)
}

const fn callout_title(callout: Callout) -> &'static str {
    match callout {
        Callout::Note => "Note",
        Callout::Tip => "Tip",
        Callout::Important => "Important",
        Callout::Warning => "Warning",
        Callout::Caution => "Caution",
    }
}

const fn checkbox(is_done: bool) -> &'static str {
    if is_done { "☑ " } else { "☐ " }
}

/// Returns whether the HTML is only a comment, which a reader never sees.
fn is_comment(html: &str) -> bool {
    let html = html.trim();
    html.starts_with("<!--") && html.find("-->").is_some_and(|end| end + 3 == html.len())
}

//! Edits, parses, and highlights Markdown, and indexes a folder of Markdown files.
//!
//! The crate never rewrites a document. The text changes only where the user, a
//! command, or a merge changes it. The functions block. Call the ones that read files
//! in the background.
//!
//! 1. Read a file with [`document::Contents::read`] in the background, and pass the
//!    result to [`document::Document::new`].
//! 2. Parse the text with [`markdown::Markdown::parse`]. The blocks cover all lines
//!    of the text, so a list with one row for each block shows the whole document.
//! 3. Send each key to [`document::Document`] or to a function of [`editing`]. Then
//!    call [`markdown::Markdown::update`], which returns the rows to draw again.
//! 4. Draw a line with [`markdown::Block::present`]. Pass `true` for `shows_marks`
//!    when the insertion point is in the line. Skip the lines for which
//!    [`markdown::Block::is_mark_line`] is true, unless the insertion point is in the
//!    block.
//! 5. Color a code block with [`highlight::highlight`].
//! 6. Save with [`document::Contents::write`] in the background, and then call
//!    [`document::Document::mark_saved`]. After [`Error::ChangedOnDisk`], read the
//!    file again and call [`document::Document::merge`].
//! 7. Open the folder with [`library::Library::open`] in the background. Its index
//!    finds files, text, tags, backlinks, and broken links.
//! 8. Export or copy the document with the functions of [`export`].
//! 9. Count the words of the document or of the selection with
//!    [`statistics::Statistics::of`].
//!
//! ```
//! use stet_core::{
//!     document::{Contents, Document, Motion},
//!     editing,
//!     markdown::Markdown,
//! };
//!
//! let mut document = Document::new(Contents::from_bytes(b"- *one*".to_vec())?);
//! let mut markdown = Markdown::parse(document.text());
//! let block = &markdown.blocks()[0];
//! assert_eq!(block.present(block.lines()[0].clone(), false).text, "one");
//!
//! document.go(Motion::DocumentEnd, false);
//! document.apply(&editing::insert_line_break(&document, &markdown));
//! assert_eq!(document.text(), "- *one*\n- ");
//! assert_eq!(markdown.update(document.text()).new, 0..2);
//! # Ok::<(), stet_core::Error>(())
//! ```

#![forbid(unsafe_code)]

mod control;
pub mod document;
pub mod editing;
mod error;
pub mod export;
pub mod highlight;
pub mod library;
pub mod markdown;
mod parallel;
mod script;
pub mod statistics;
#[cfg(test)]
mod testing;
mod text;
mod url;
mod visible;

pub use self::{control::Control, error::Error};

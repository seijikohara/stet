//! The macOS functions that Stet needs.
//!
//! This crate contains all calls to the frameworks of macOS and therefore all
//! `unsafe` code of the app. It does not depend on a user interface framework.

mod defaults;
mod files;
mod instance;
mod print;
mod spelling;
mod termination;
mod watcher;
mod window_frame;

pub use defaults::{read_text, write_text};
pub use files::{copy_html, file_from_url, move_to_trash, reveal_in_finder};
pub use instance::show_earlier_instance;
pub use print::{PrintTarget, print_html};
pub use spelling::{Misspelling, check_spelling, guess_words};
pub use termination::ask_before_quit;
pub use watcher::FolderWatcher;
pub use window_frame::WindowFrame;

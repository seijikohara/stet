//! The parts of this Mac that the app changes.
//!
//! The tests and the example with the screenshots replace them, so that they never
//! touch the files of the user.

use std::path::{Path, PathBuf};

use gpui_kit::{App, Global};

/// The folder below `~/Library/Application Support`.
const SUPPORT_FOLDER: &str = "Library/Application Support/Stet";

/// The functions and the folders of this Mac.
#[derive(Clone, Debug)]
pub struct Environment {
    /// The folder for the drafts and for the decisions of the user.
    pub support: PathBuf,
    /// Whether the app follows changes of the files.
    pub watches_files: bool,
    /// Moves a file to the Trash.
    pub trash: fn(&Path) -> Result<(), String>,
    /// Copies a formatted text and its plain form.
    pub copy_html: fn(&str, &str),
}

impl Global for Environment {}

impl Environment {
    /// Uses this Mac.
    pub fn install(cx: &mut App) {
        cx.set_global(Self {
            support: std::env::home_dir()
                .unwrap_or_default()
                .join(SUPPORT_FOLDER),
            watches_files: true,
            trash: stet_macos::move_to_trash,
            copy_html: stet_macos::copy_html,
        });
    }

    /// Keeps all changes in a folder.
    pub fn isolate(support: PathBuf, cx: &mut App) {
        cx.set_global(Self {
            support,
            watches_files: false,
            trash: |file| std::fs::remove_file(file).map_err(|error| error.to_string()),
            copy_html: |_, _| {},
        });
    }

    /// Returns the current environment.
    pub fn get(cx: &App) -> &Self {
        cx.global()
    }

    /// Returns the folder with the documents that have no file yet.
    pub fn drafts(&self) -> PathBuf {
        self.support.join("Drafts")
    }

    /// Returns the file that exists while the app opens the documents of the last session.
    pub fn restore_mark(&self) -> PathBuf {
        self.support.join("restoring")
    }

    /// Returns the file with the places that the user decided to keep.
    pub fn kept(&self) -> PathBuf {
        self.support.join("kept.json")
    }
}

//! The folder and the documents of the last session.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::App;
use stet_core::{
    Error,
    document::{Contents, KnownEncoding, TEMPORARY_PREFIX},
};

use crate::{
    environment::Environment,
    settings::{SavedTab, Settings},
};

/// The result of reading a document.
type ReadFile = Result<(Contents, KnownEncoding), Error>;

/// The folder and the documents that open at the start.
#[derive(Clone, Debug)]
pub struct Session {
    pub folder: Option<PathBuf>,
    pub active: Option<PathBuf>,
    tabs: Vec<SavedTab>,
    drafts: PathBuf,
}

impl Session {
    /// Returns the session that the settings contain.
    pub fn last(cx: &App) -> Self {
        let values = Settings::get(cx);
        let reopens = values.reopens_folder;
        let tabs = values.tabs.iter();
        let folder = values.folders.first();
        Self {
            folder: folder
                .filter(|folder| reopens && values.has_folder && folder.is_dir())
                .cloned(),
            active: values
                .tabs
                .get(values.active_tab)
                .map(|tab| tab.path.clone()),
            tabs: tabs
                .filter(|tab| reopens || tab.is_draft)
                .cloned()
                .collect(),
            drafts: Environment::get(cx).drafts(),
        }
    }

    /// Reads the documents of the list, and the drafts that the list does not contain.
    /// The last session can end before it saves the list.
    ///
    /// The result has no file that is gone.
    pub fn read(mut self) -> Vec<(SavedTab, ReadFile)> {
        self.tabs.extend(self.other_drafts());
        let documents = self.tabs.into_iter().map(|tab| {
            let contents = read(&tab);
            (tab, contents)
        });
        documents
            .filter(|(_, contents)| {
                !matches!(contents, Err(Error::Read { source, .. })
                    if source.kind() == io::ErrorKind::NotFound)
            })
            .collect()
    }

    fn other_drafts(&self) -> Vec<SavedTab> {
        let Ok(files) = fs::read_dir(&self.drafts) else {
            // The first draft creates the folder.
            return Vec::new();
        };
        let has_text = |path: &PathBuf| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            path.extension().is_some_and(|extension| extension == "md")
                && !name.starts_with(TEMPORARY_PREFIX)
                && path.metadata().is_ok_and(|metadata| metadata.len() > 0)
        };
        let mut paths: Vec<PathBuf> = files
            .filter_map(|file| Some(file.ok()?.path()))
            .filter(has_text)
            .filter(|path| self.tabs.iter().all(|tab| tab.path != *path))
            .collect();
        paths.sort();
        let draft = |path| SavedTab {
            path,
            is_draft: true,
            position: 0,
            known: KnownEncoding::default(),
        };
        paths.into_iter().map(draft).collect()
    }
}

fn read(tab: &SavedTab) -> ReadFile {
    if !tab.is_draft {
        return Contents::read_known(&tab.path, Some(&tab.known));
    }
    // Only Stet writes a draft. The app can end between a save and the change of the list.
    let contents = Contents::read_as(&tab.path, Some(tab.known.encoding))?;
    let known = contents.known_encoding(&tab.path)?;
    Ok((contents, known))
}

/// A file that exists while the app opens the documents of the last session.
///
/// A document can end the app while it opens. The file then stays, and the next start
/// opens no document. Without the file, the app could never start again.
#[derive(Debug)]
pub struct RestoreMark {
    path: PathBuf,
}

impl RestoreMark {
    /// Removes the file of the last start, and returns whether it was there.
    pub fn take(path: &Path) -> bool {
        fs::remove_file(path).is_ok()
    }

    /// Creates the file. The value removes it at its end.
    pub fn set(path: PathBuf) -> Self {
        let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
        if let Err(error) = folder.and_then(|()| fs::write(&path, "")) {
            log::warn!("Cannot write {}: {error}", path.display());
        }
        Self { path }
    }
}

impl Drop for RestoreMark {
    fn drop(&mut self) {
        Self::take(&self.path);
    }
}

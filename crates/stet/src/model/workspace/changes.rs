//! The commands that change many files, and their common undo.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{App, AppContext as _, Context, Entity, SharedString, Window};
use stet_core::{
    Error,
    library::{FileChange, FileReplacement, Renamed},
};

use super::{Workspace, WorkspaceEvent};
use crate::{format, model::Tab};

/// A message names this number of files that the app skipped.
const SKIPPED_LIMIT: usize = 3;

/// A command that [`Workspace::undo_changes`] can take back.
#[derive(Debug)]
pub(super) enum LastChange {
    Files(Vec<FileChange>),
    Rename(Arc<Renamed>),
}

/// The result of a command that changed many files.
#[derive(Debug, Default)]
struct Outcome {
    changes: Vec<FileChange>,
    /// The reasons for the files that the app did not change.
    skipped: Vec<String>,
}

impl Outcome {
    fn add(&mut self, path: &Path, result: Result<FileChange, Error>, reason: &str) {
        match result {
            Ok(change) => self.changes.push(change),
            Err(Error::ChangedOnDisk(_)) => self.skip(path, reason),
            Err(error) => self.skipped.push(error.to_string()),
        }
    }

    fn skip(&mut self, path: &Path, reason: &str) {
        self.skipped
            .push(format!("{} {reason}", format::name(path)));
    }

    /// Returns the reasons for the skipped files.
    fn explanation(&self) -> Option<SharedString> {
        if self.skipped.is_empty() {
            return None;
        }
        let shown = self.skipped.iter().take(SKIPPED_LIMIT);
        let reasons = shown
            .map(|reason| format!("{reason}. "))
            .collect::<String>();
        let count = format::count(self.skipped.len(), "document");
        let rest = self.skipped.len().saturating_sub(SKIPPED_LIMIT);
        let rest = if rest > 0 {
            format!("Stet also skipped {} more.", format::digits(rest))
        } else {
            String::new()
        };
        let text = format!("Stet did not change {count}. {reasons}{rest}");
        Some(text.trim_end().to_owned().into())
    }
}

/// A file on the disk, and the operation that changes it.
type Operation = Box<dyn FnOnce() -> Result<FileChange, Error> + Send>;

impl Workspace {
    /// Returns the text of the documents that differ from their files.
    pub fn unsaved_texts(&self, cx: &App) -> HashMap<Arc<Path>, String> {
        let tabs = self.tabs().map(|tab| tab.read(cx));
        tabs.filter(|tab| !tab.is_draft() && tab.is_unsaved(cx))
            .map(|tab| {
                let text = tab.editor().read(cx).document().text().to_owned();
                (Arc::from(tab.path()), text)
            })
            .collect()
    }

    /// Returns whether [`Workspace::undo_changes`] has an effect.
    pub fn can_undo_changes(&self) -> bool {
        self.last_change.is_some()
    }

    /// Replaces text in the files that the user selected. A document with unsaved text
    /// changes only in its editor.
    pub fn replace_in_folder(
        &mut self,
        files: Vec<FileReplacement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        const REASON: &str = "changed after the search";
        let counts: HashMap<_, _> = files
            .iter()
            .map(|file| (file.path.to_path_buf(), file.replacements.len()))
            .collect();
        let mut outcome = Outcome::default();
        let mut operations = Vec::new();
        for file in files {
            let Some(tab) = self.unsaved_tab(&file.path, cx) else {
                let path = file.path.to_path_buf();
                operations.push((path, Box::new(move || file.apply()) as Operation));
                continue;
            };
            match file.edit(tab.read(cx).editor().read(cx).document()) {
                Some((edit, change)) => {
                    tab.update(cx, |tab, cx| tab.apply(edit, window, cx));
                    outcome.changes.push(change);
                }
                None => outcome.skip(&file.path, REASON),
            }
        }
        self.change_files(operations, outcome, REASON, cx, move |this, outcome, cx| {
            let count = outcome.changes.iter().map(|change| counts[&change.path]);
            let title = if outcome.changes.is_empty() {
                "Stet replaced nothing".to_owned()
            } else {
                format!(
                    "Replaced {} in {}",
                    format::count(count.sum(), "match"),
                    format::count(outcome.changes.len(), "document")
                )
            };
            let explanation = outcome.explanation();
            this.last_change =
                (!outcome.changes.is_empty()).then_some(LastChange::Files(outcome.changes));
            this.report(title, explanation, cx);
        });
    }

    /// Takes back the last rename, or the last replacement in the folder.
    pub fn undo_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.last_change.take() {
            Some(LastChange::Files(changes)) => self.restore_files(changes, window, cx),
            Some(LastChange::Rename(renamed)) => {
                // The user can try again after a failure that changed nothing.
                self.last_change = Some(LastChange::Rename(Arc::clone(&renamed)));
                self.undo_rename(renamed, window, cx);
            }
            None => {}
        }
    }

    /// Restores files. A file with a later change stays as it is.
    fn restore_files(
        &mut self,
        changes: Vec<FileChange>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        const REASON: &str = "has later changes";
        let mut outcome = Outcome::default();
        let mut operations = Vec::new();
        for change in changes {
            let Some(tab) = self.unsaved_tab(&change.path, cx) else {
                let path = change.path.clone();
                let undo = move || change.undo().map(|()| change);
                operations.push((path, Box::new(undo) as Operation));
                continue;
            };
            match change.undo_edit(tab.read(cx).editor().read(cx).document()) {
                Some(edit) => {
                    tab.update(cx, |tab, cx| tab.apply(edit, window, cx));
                    outcome.changes.push(change);
                }
                None => outcome.skip(&change.path, REASON),
            }
        }
        self.change_files(operations, outcome, REASON, cx, |this, outcome, cx| {
            let title = if outcome.changes.is_empty() {
                "Stet restored nothing".to_owned()
            } else {
                let count = format::count(outcome.changes.len(), "document");
                format!("Restored {count}")
            };
            this.report(title, outcome.explanation(), cx);
        });
    }

    /// Returns the open document of a file if the disk does not have its complete text.
    fn unsaved_tab(&self, path: &Path, cx: &App) -> Option<Entity<Tab>> {
        let tab = self.tabs().find(|tab| tab.read(cx).path() == path)?;
        tab.read(cx).is_unsaved(cx).then(|| tab.clone())
    }

    /// Changes files in the background, and then calls `finish`. The open documents do not
    /// write their files at the same time.
    fn change_files(
        &self,
        operations: Vec<(PathBuf, Operation)>,
        mut outcome: Outcome,
        reason: &'static str,
        cx: &mut Context<Self>,
        finish: impl FnOnce(&mut Self, Outcome, &mut Context<Self>) + 'static,
    ) {
        let paths: Vec<_> = operations.iter().map(|(path, _)| path.clone()).collect();
        let is_changed = |tab: &&Entity<Tab>| paths.iter().any(|path| tab.read(cx).path() == path);
        let held: Vec<_> = self.tabs().filter(is_changed).cloned().collect();
        for tab in &held {
            tab.update(cx, Tab::hold);
        }
        let changing = cx.background_spawn(async move {
            for (path, operation) in operations {
                outcome.add(&path, operation(), reason);
            }
            outcome
        });
        cx.spawn(async move |this, cx| {
            let outcome = changing.await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| {
                for tab in held {
                    tab.update(cx, Tab::release);
                }
                this.files_changed(paths, cx);
                finish(this, outcome, cx);
            });
        })
        .detach();
    }

    pub(super) fn report(
        &self,
        title: String,
        explanation: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        cx.emit(WorkspaceEvent::FilesChanged {
            title: title.into(),
            explanation,
        });
        cx.notify();
    }
}

//! The commands that change many files, and their common undo.

use std::{collections::HashMap, path::Path, sync::Arc};

use gpui_kit::{App, AppContext as _, Context, Entity, SharedString, Window};
use stet_core::{
    Control, Error,
    library::{FileChange, FileReplacement, Index, Renamed, SearchQuery},
};

use super::{RESTORE_HELP, Workspace, WorkspaceEvent};
use crate::{format, model::Tab};

/// A message names this number of files that the app skipped.
const SKIPPED_LIMIT: usize = 3;
/// The reason for a file whose text differs from the text of the search.
const CHANGED_AFTER_SEARCH: &str = "changed after the search";
/// The reason for a file whose text differs from the text after the replacement.
const CHANGED_LATER: &str = "has later changes";
/// The reason for a file that a replacement could damage. The folder does not contain the
/// text of the file, also when the user selected an encoding for the open document.
const UNCERTAIN_ENCODING: &str =
    "can have several encodings. Open the file, and convert it to UTF-8";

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
    /// The changes that the app could not take back.
    remaining: Vec<FileChange>,
}

impl Outcome {
    /// Explains why the app did not change a file. `reason` is for a file with other text.
    fn explain(&mut self, path: &Path, error: &Error, reason: &str) {
        match error {
            Error::ChangedOnDisk(_) => self.skip(path, reason),
            Error::UncertainEncoding(_) => self.skip(path, UNCERTAIN_ENCODING),
            // The message does not contain the name of the file.
            Error::UnknownEncoding => {
                self.skipped
                    .push(format!("{}: {error}", format::name(path)));
            }
            _ => self.skipped.push(error.to_string()),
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

/// A step of a command that works on the disk.
enum Operation {
    Replace(FileReplacement),
    Restore(FileChange),
    /// Finds the files that the replacement ignored because of their encoding.
    FindUncertain(Arc<Index>, SearchQuery),
}

impl Operation {
    /// Returns the file that the step changes.
    fn path(&self) -> Option<&Path> {
        match self {
            Self::Replace(file) => Some(&file.path),
            Self::Restore(change) => Some(&change.path),
            Self::FindUncertain(..) => None,
        }
    }

    fn run(self, outcome: &mut Outcome) {
        match self {
            Self::Replace(file) => match file.apply() {
                Ok(change) => outcome.changes.push(change),
                Err(error) => outcome.explain(&file.path, &error, CHANGED_AFTER_SEARCH),
            },
            Self::Restore(change) => match change.undo() {
                Ok(()) => outcome.changes.push(change),
                Err(error) => {
                    outcome.explain(&change.path, &error, CHANGED_LATER);
                    outcome.remaining.push(change);
                }
            },
            Self::FindUncertain(index, query) => {
                // The same query already had results, so it has no error.
                let files = index.uncertain_matches(&query, &Control::default());
                for path in files.unwrap_or_default() {
                    outcome.skip(&path, UNCERTAIN_ENCODING);
                }
            }
        }
    }
}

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

    /// Replaces the matches of `query` in the files that the user selected. A document with
    /// unsaved text changes only in its editor.
    pub fn replace_in_folder(
        &mut self,
        files: Vec<FileReplacement>,
        query: SearchQuery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let counts: HashMap<_, _> = files
            .iter()
            .map(|file| (file.path.to_path_buf(), file.replacements.len()))
            .collect();
        let mut outcome = Outcome::default();
        let mut operations = Vec::new();
        for file in files {
            let Some(tab) = self.unsaved_tab(&file.path, cx) else {
                operations.push(Operation::Replace(file));
                continue;
            };
            match file.edit(tab.read(cx).editor().read(cx).document()) {
                Some((edit, change)) => {
                    tab.update(cx, |tab, cx| tab.apply(edit, window, cx));
                    outcome.changes.push(change);
                }
                None => outcome.skip(&file.path, CHANGED_AFTER_SEARCH),
            }
        }
        if let Some(index) = self.index.clone() {
            operations.push(Operation::FindUncertain(index, query));
        }
        let finish = move |this: &mut Self,
                           outcome: Outcome,
                           is_same_folder: bool,
                           cx: &mut Context<Self>| {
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
            let can_undo = is_same_folder && !outcome.changes.is_empty();
            // A replacement without a change keeps the changes before it.
            if can_undo {
                this.last_change = Some(LastChange::Files(outcome.changes));
            }
            this.report(title, explanation, can_undo, cx);
        };
        self.change_files(operations, outcome, cx, finish);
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

    /// Restores files. A file with a later change stays as it is. The user can repeat the
    /// undo for the files that the app could not restore.
    fn restore_files(
        &mut self,
        changes: Vec<FileChange>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut outcome = Outcome::default();
        let mut operations = Vec::new();
        for change in changes {
            let Some(tab) = self.unsaved_tab(&change.path, cx) else {
                operations.push(Operation::Restore(change));
                continue;
            };
            match change.undo_edit(tab.read(cx).editor().read(cx).document()) {
                Some(edit) => {
                    tab.update(cx, |tab, cx| tab.apply(edit, window, cx));
                    outcome.changes.push(change);
                }
                None => {
                    outcome.skip(&change.path, CHANGED_LATER);
                    outcome.remaining.push(change);
                }
            }
        }
        let finish =
            |this: &mut Self, outcome: Outcome, is_same_folder: bool, cx: &mut Context<Self>| {
                let title = if outcome.changes.is_empty() {
                    "Stet restored nothing".to_owned()
                } else {
                    let count = format::count(outcome.changes.len(), "document");
                    format!("Restored {count}")
                };
                let mut explanation = outcome.explanation();
                // The user can start another command before the end of the undo.
                if is_same_folder && this.last_change.is_none() && !outcome.remaining.is_empty() {
                    explanation = explanation.map(|text| format!("{text} {RESTORE_HELP}.").into());
                    this.last_change = Some(LastChange::Files(outcome.remaining));
                }
                this.report(title, explanation, false, cx);
            };
        self.change_files(operations, outcome, cx, finish);
    }

    /// Returns the open document of a file if the disk does not have its complete text.
    fn unsaved_tab(&self, path: &Path, cx: &App) -> Option<Entity<Tab>> {
        let tab = self.tabs().find(|tab| tab.read(cx).path() == path)?;
        tab.read(cx).is_unsaved(cx).then(|| tab.clone())
    }

    /// Changes files in the background, and then calls `finish`. Its third argument tells
    /// whether the same folder is still open. The open documents do not write their files at
    /// the same time.
    fn change_files(
        &self,
        operations: Vec<Operation>,
        mut outcome: Outcome,
        cx: &mut Context<Self>,
        finish: impl FnOnce(&mut Self, Outcome, bool, &mut Context<Self>) + 'static,
    ) {
        let paths = operations.iter().filter_map(Operation::path);
        let paths: Vec<_> = paths.map(Path::to_owned).collect();
        let is_changed = |tab: &&Entity<Tab>| paths.iter().any(|path| tab.read(cx).path() == path);
        let held: Vec<_> = self.tabs().filter(is_changed).cloned().collect();
        for tab in &held {
            tab.update(cx, Tab::hold);
        }
        let root = self.root().map(Path::to_owned);
        let changing = cx.background_spawn(async move {
            for operation in operations {
                operation.run(&mut outcome);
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
                let is_same_folder = this.root() == root.as_deref();
                finish(this, outcome, is_same_folder, cx);
            });
        })
        .detach();
    }

    /// Reports the end of a command. The message offers the undo if `can_undo` is true.
    pub(super) fn report(
        &self,
        title: String,
        explanation: Option<SharedString>,
        can_undo: bool,
        cx: &mut Context<Self>,
    ) {
        cx.emit(WorkspaceEvent::FilesChanged {
            title: title.into(),
            explanation,
            can_undo,
        });
        cx.notify();
    }
}

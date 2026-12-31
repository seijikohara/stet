//! The commands that change many files, and their common undo.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    time::Instant,
};

use futures_channel::oneshot;
use gpui_kit::{App, AppContext as _, Context, Entity, SharedString, Window};
use stet_core::{
    Control, Error,
    document::{Contents, KnownEncoding},
    library::{FileChange, FileReplacement, Index, RenameFailure, Renamed, SearchQuery},
};

use super::{RESTORE_HELP, Workspace, WorkspaceEvent};
use crate::{
    format,
    model::{Tab, after_save},
};

/// A message names this number of files that the app skipped.
const SKIPPED_LIMIT: usize = 3;
/// The reason for a file whose text differs from the text of the search.
const CHANGED_AFTER_SEARCH: &str = "changed after the search";
/// The reason for a file whose text differs from the text after the replacement.
const CHANGED_LATER: &str = "has later changes";
/// The reason for a file that a replacement or a rename could damage. The folder contains the
/// text of the file after the user selected an encoding.
const UNCERTAIN_ENCODING: &str =
    "can have several encodings. Open the file, and choose its encoding";
/// The reason for a file that the command did not reach before the end of the app.
const STOPPED: &str = "keeps its text, because Stet was about to quit";

/// A command that [`Workspace::undo_changes`] can take back.
#[derive(Debug)]
pub(super) enum LastChange {
    Files(Vec<FileChange>),
    Rename(Arc<Renamed>),
}

/// Shows the result of a command in the window. The result is the value for [`Waiting`].
type Finish = Box<dyn FnOnce(&mut Workspace, &mut Context<Workspace>) -> bool>;

/// Informs a command that waits for the end of another one. The value is `false` if a
/// rename failed. The user must see the error, and must be able to correct the links, before
/// the app quits.
pub(super) type Waiting = oneshot::Sender<bool>;

/// A command that changes files in the background.
pub(super) struct FileCommand {
    id: usize,
    /// Asks the command to stop before its next file. A rename ignores it.
    control: Control,
    /// Changes the files.
    changing: Pin<Box<dyn Future<Output = Finish>>>,
    /// Informs the commands that wait for the end.
    waiting: Vec<Waiting>,
}

/// A rename that waits until the disk has the text of the documents.
pub(super) struct PreparedMove {
    id: usize,
    tabs: Vec<Entity<Tab>>,
    start: StartMove,
    /// Informs the commands that wait for the end.
    waiting: Vec<Waiting>,
}

/// Starts to move a file. The second argument is whether the disk has the text of all
/// documents. The third argument gets a message at the end of the command.
type StartMove = Box<dyn FnOnce(&mut Workspace, bool, Vec<Waiting>, &mut Context<Workspace>)>;

/// A file that a command wrote, with its encoding before the write and after it.
#[derive(Debug)]
pub(super) struct Write {
    pub(super) path: PathBuf,
    pub(super) old: KnownEncoding,
    pub(super) new: KnownEncoding,
    /// Whether the app has to remember the new encoding, because the bytes do not show it.
    pub(super) hides_encoding: bool,
}

impl Write {
    /// Returns the write of a finished change.
    fn of(change: &FileChange) -> Option<Self> {
        // The change encoded both texts already, so the function has no error.
        let (old, new) = change.known_encodings().ok()?;
        let (_, hides_encoding) = change.hides_encodings();
        Some(Self {
            path: change.path.clone(),
            old,
            new,
            hides_encoding,
        })
    }

    /// Returns the write that took a change back.
    fn of_undo(change: &FileChange) -> Option<Self> {
        let (old, new) = change.known_encodings().ok()?;
        let (hides_encoding, _) = change.hides_encodings();
        Some(Self {
            path: change.path.clone(),
            old: new,
            new: old,
            hides_encoding,
        })
    }

    /// Returns the writes of a rename, or of its undo. The paths are the ones after the move.
    pub(super) fn of_rename(result: &Result<Renamed, RenameFailure>) -> Vec<Self> {
        let renamed = match result {
            Ok(renamed) => Some(renamed),
            Err(failure) => failure.partial.as_ref().map(|partial| &partial.renamed),
        };
        let changes = renamed.into_iter().flat_map(|renamed| &renamed.changes);
        changes.filter_map(Self::of).collect()
    }
}

/// The result of a command that changed many files.
#[derive(Debug, Default)]
pub(super) struct Outcome {
    changes: Vec<FileChange>,
    /// The files that the app wrote. A change of an open document can be only in its editor.
    writes: Vec<Write>,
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

    /// Skips a step that the command did not reach.
    fn stop(&mut self, operation: Operation) {
        if let Some(path) = operation.path() {
            self.skip(path, STOPPED);
        }
        if let Operation::Restore(change) = operation {
            self.remaining.push(change);
        }
    }

    /// Returns the reasons for the skipped files.
    fn explanation(&self) -> Option<SharedString> {
        self.explain_all("did not change")
    }

    fn explain_all(&self, result: &str) -> Option<SharedString> {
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
        let text = format!("Stet {result} {count}. {reasons}{rest}");
        Some(text.trim_end().to_owned().into())
    }
}

/// Explains which documents keep their links during a rename, because their bytes do not
/// decide their encoding. `is_done` is whether the rename is complete.
pub fn explain_uncertain(files: &[Arc<Path>], is_done: bool) -> Option<SharedString> {
    let mut outcome = Outcome::default();
    for path in files {
        outcome.skip(path, UNCERTAIN_ENCODING);
    }
    if is_done {
        outcome.explanation()
    } else {
        outcome.explain_all("does not change")
    }
}

/// A step of a command that works on the disk.
enum Operation {
    /// Replaces text. The second value is the known encoding of the file at the start of the
    /// command.
    Replace(FileReplacement, Option<KnownEncoding>),
    Restore(FileChange),
    /// Finds the files that the replacement ignored because of their encoding.
    FindUncertain(Arc<Index>, SearchQuery),
}

impl Operation {
    /// Returns the file that the step changes.
    fn path(&self) -> Option<&Path> {
        match self {
            Self::Replace(file, _) => Some(&file.path),
            Self::Restore(change) => Some(&change.path),
            Self::FindUncertain(..) => None,
        }
    }

    fn run(self, outcome: &mut Outcome, control: &Control) {
        match self {
            Self::Replace(file, known) => match file.apply(known.as_ref()) {
                Ok(change) => {
                    outcome.writes.extend(Write::of(&change));
                    outcome.changes.push(change);
                }
                Err(error) => outcome.explain(&file.path, &error, CHANGED_AFTER_SEARCH),
            },
            Self::Restore(change) => match change.undo() {
                Ok(()) => {
                    outcome.writes.extend(Write::of_undo(&change));
                    outcome.changes.push(change);
                }
                Err(error) => {
                    outcome.explain(&change.path, &error, CHANGED_LATER);
                    outcome.remaining.push(change);
                }
            },
            Self::FindUncertain(index, query) => {
                // The same query already had results, so the only error is the
                // cancellation.
                let files = index.uncertain_matches(&query, control);
                for path in files.unwrap_or_default() {
                    outcome.skip(&path, UNCERTAIN_ENCODING);
                }
            }
        }
    }
}

/// Runs the steps in their order. After a cancellation, the other files keep their text.
fn run(
    operations: impl IntoIterator<Item = Operation>,
    mut outcome: Outcome,
    control: &Control,
) -> Outcome {
    for operation in operations {
        if control.is_canceled() {
            outcome.stop(operation);
        } else {
            operation.run(&mut outcome, control);
        }
    }
    outcome
}

impl Workspace {
    /// Returns the contents of the documents that differ from their files.
    pub fn unsaved_contents(&self, cx: &App) -> HashMap<Arc<Path>, Contents> {
        let tabs = self.tabs().map(|tab| tab.read(cx));
        tabs.filter(|tab| !tab.is_draft() && tab.is_unsaved(cx))
            .map(|tab| {
                let contents = tab.editor().read(cx).document().contents();
                (Arc::from(tab.path()), contents)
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
        // Another command can have written the files after the search.
        let mut encodings = self.encodings(cx);
        for file in files {
            let Some(tab) = self.unsaved_tab(&file.path, cx) else {
                let known = encodings.remove(&*file.path);
                operations.push(Operation::Replace(file, known));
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
        let finish = move |this: &mut Self, outcome, is_same_folder, cx: &mut Context<Self>| {
            this.finish_replacement(&counts, outcome, is_same_folder, cx);
        };
        self.change_files(operations, outcome, finish, cx);
    }

    fn finish_replacement(
        &mut self,
        counts: &HashMap<PathBuf, usize>,
        outcome: Outcome,
        is_same_folder: bool,
        cx: &mut Context<Self>,
    ) {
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
            self.last_change = Some(LastChange::Files(outcome.changes));
        }
        self.report(title, explanation, can_undo, cx);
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
        self.change_files(operations, outcome, Self::finish_restoring, cx);
    }

    fn finish_restoring(&mut self, outcome: Outcome, is_same_folder: bool, cx: &mut Context<Self>) {
        let title = if outcome.changes.is_empty() {
            "Stet restored nothing".to_owned()
        } else {
            let count = format::count(outcome.changes.len(), "document");
            format!("Restored {count}")
        };
        let mut explanation = outcome.explanation();
        // The user can start another command before the end of the undo.
        if is_same_folder && self.last_change.is_none() && !outcome.remaining.is_empty() {
            explanation = explanation.map(|text| format!("{text} {RESTORE_HELP}.").into());
            self.last_change = Some(LastChange::Files(outcome.remaining));
        }
        self.report(title, explanation, false, cx);
    }

    /// Returns the open document of a file if the disk does not have its complete text.
    fn unsaved_tab(&self, path: &Path, cx: &App) -> Option<Entity<Tab>> {
        let tab = self.tabs().find(|tab| tab.read(cx).path() == path)?;
        tab.read(cx).is_unsaved(cx).then(|| tab.clone())
    }

    /// Changes files in the background. The open documents do not write their files at the
    /// same time. The third argument of `finish` is whether the folder is still the same.
    fn change_files(
        &mut self,
        operations: Vec<Operation>,
        outcome: Outcome,
        finish: impl FnOnce(&mut Self, Outcome, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let paths = operations.iter().filter_map(Operation::path);
        let paths: Vec<_> = paths.map(Path::to_owned).collect();
        let is_changed = |tab: &&Entity<Tab>| paths.iter().any(|path| tab.read(cx).path() == path);
        let held: Vec<_> = self.tabs().filter(is_changed).cloned().collect();
        for tab in &held {
            tab.update(cx, Tab::hold);
        }
        let root = self.root().map(Path::to_owned);
        self.start_command(
            move |control| run(operations, outcome, control),
            move |this, mut outcome, cx| {
                this.follow_changes(std::mem::take(&mut outcome.writes), cx);
                for tab in held {
                    tab.update(cx, Tab::release);
                }
                this.files_changed(paths, cx);
                let is_same_folder = this.root() == root.as_deref();
                finish(this, outcome, is_same_folder, cx);
                true
            },
            Vec::new(),
            cx,
        );
    }

    /// Saves the documents, and then calls `start`. The app does not quit before the end of
    /// the command.
    pub(super) fn prepare_move(
        &mut self,
        tabs: Vec<Entity<Tab>>,
        start: impl FnOnce(&mut Self, bool, Vec<Waiting>, &mut Context<Self>) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.command_count;
        self.command_count += 1;
        self.prepared.push(PreparedMove {
            id,
            tabs: tabs.clone(),
            start: Box::new(start),
            waiting: Vec::new(),
        });
        after_save(tabs, window, cx, move |this, is_saved, _, cx| {
            // `stop_changes_before` can be faster than this task.
            let index = this.prepared.iter().position(|prepared| prepared.id == id);
            if let Some(index) = index {
                let prepared = this.prepared.remove(index);
                (prepared.start)(this, is_saved, prepared.waiting, cx);
            }
        });
    }

    /// Runs `operation` in the background, and passes its result to `finish`. The app does
    /// not quit during the operation. `waiting` gets the result of `finish`.
    pub(super) fn start_command<R: Send + 'static>(
        &mut self,
        operation: impl FnOnce(&Control) -> R + Send + 'static,
        finish: impl FnOnce(&mut Self, R, &mut Context<Self>) -> bool + 'static,
        waiting: Vec<Waiting>,
        cx: &mut Context<Self>,
    ) {
        let control = Control::default();
        let (sender, ended) = oneshot::channel();
        let changing = cx.background_spawn({
            let control = control.clone();
            async move {
                let result = operation(&control);
                // The window can be closed.
                let _ = sender.send(());
                result
            }
        });
        let id = self.command_count;
        self.command_count += 1;
        self.commands.push(FileCommand {
            id,
            control,
            changing: Box::pin(async move {
                let result = changing.await;
                Box::new(move |this: &mut Self, cx: &mut Context<Self>| finish(this, result, cx))
                    as Finish
            }),
            waiting,
        });
        cx.spawn(async move |this, cx| {
            // The window can be closed.
            let _ = ended.await;
            let _ = this.update(cx, |this, cx| {
                // `stop_changes_before` can be faster than this task.
                let index = this.commands.iter().position(|command| command.id == id);
                if let Some(index) = index {
                    let command = this.commands.remove(index);
                    let finish = cx.foreground_executor().block_on(command.changing);
                    this.finish(finish, command.waiting, cx);
                }
            });
        })
        .detach();
    }

    fn finish(&mut self, finish: Finish, waiting: Vec<Waiting>, cx: &mut Context<Self>) -> bool {
        let is_complete = finish(self, cx);
        for waiting in waiting {
            // The waiting command ends with its window.
            let _ = waiting.send(is_complete);
        }
        is_complete
    }

    /// Returns whether a replacement, a rename, or the undo of one of them changes files. A
    /// rename also counts while the app saves the documents for it.
    pub fn is_changing_files(&self) -> bool {
        !(self.commands.is_empty() && self.prepared.is_empty())
    }

    /// Stops the changes of files before their next file. Each result comes after the end
    /// of the current file. A rename continues to its end, because the links must follow
    /// the new name. The result is `false` if the rename failed.
    pub fn stop_changes(&mut self) -> Vec<oneshot::Receiver<bool>> {
        let commands = self.commands.iter_mut().map(|command| {
            command.control.cancel();
            &mut command.waiting
        });
        let prepared = self.prepared.iter_mut();
        let waiting = commands.chain(prepared.map(|prepared| &mut prepared.waiting));
        waiting
            .map(|waiting| {
                let (sender, receiver) = oneshot::channel();
                waiting.push(sender);
                receiver
            })
            .collect()
    }

    /// Stops the changes of files as [`Workspace::stop_changes`] does, and waits for their
    /// end until `deadline`. Only the end of the app needs the function, because macOS does not wait
    /// for a task. Returns `false` if a rename failed.
    pub fn stop_changes_before(&mut self, deadline: Instant, cx: &mut Context<Self>) -> bool {
        let mut is_complete = true;
        for prepared in std::mem::take(&mut self.prepared) {
            let mut tabs = prepared.tabs.iter();
            if tabs.all(|tab| tab.update(cx, |tab, cx| tab.saved_before(deadline, cx))) {
                (prepared.start)(self, true, prepared.waiting, cx);
            } else {
                // The task of `prepare_move` continues later.
                self.prepared.push(prepared);
            }
        }
        for command in &self.commands {
            command.control.cancel();
        }
        for mut command in std::mem::take(&mut self.commands) {
            let limit = deadline.saturating_duration_since(cx.background_executor().now());
            let executor = cx.foreground_executor();
            let changing = command.changing.as_mut();
            match executor.block_with_timeout(limit, changing).ok() {
                Some(finish) => is_complete &= self.finish(finish, command.waiting, cx),
                // The task of `start_command` finishes the command later.
                None => self.commands.push(command),
            }
        }
        is_complete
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

#[cfg(test)]
mod tests {
    use std::fs;

    use stet_core::document::Replacement;

    use super::*;

    #[test]
    fn a_stopped_command_does_not_start_with_the_next_file() {
        let folder = tempfile::tempdir().unwrap();
        let changes = ["a.md", "b.md", "c.md"].map(|name| {
            let path = folder.path().join(name);
            fs::write(&path, "job").unwrap();
            let old = Contents::read(&path).unwrap();
            let change = FileChange::new(path, old, &[Replacement::new(0..3, "task")]);
            change.apply().unwrap();
            change
        });
        let control = Control::default();
        // The app quits during the work on the first file.
        let operations = changes.clone().into_iter().map(|change| {
            if change == changes[1] {
                control.cancel();
            }
            Operation::Restore(change)
        });
        let outcome = run(operations, Outcome::default(), &control);
        let texts = changes
            .each_ref()
            .map(|change| fs::read_to_string(&change.path).unwrap());
        assert_eq!(texts, ["job", "task", "task"]);
        assert_eq!(outcome.changes, changes[..1]);
        // The user can repeat the undo for the other files.
        assert_eq!(outcome.remaining, changes[1..]);
        assert_eq!(
            outcome.explanation().unwrap(),
            "Stet did not change 2 documents. b.md keeps its text, because Stet was about to \
             quit. c.md keeps its text, because Stet was about to quit."
        );
    }
}

//! The open folder and the open documents.

mod changes;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use futures_channel::mpsc;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Task, Window,
};
use stet_core::{
    Control, Error,
    document::{Contents, Encoding, KnownEncoding},
    export,
    library::{
        BrokenLink, Destination, Encodings, FileKind, Index, Library, Rename, RenameFailure,
        Renamed,
    },
    markdown::Link,
};
use stet_macos::FolderWatcher;

pub use self::changes::explain_uncertain;
use self::changes::{FileCommand, LastChange, PreparedMove, Waiting, Write};
use super::{
    after_save,
    kept::Kept,
    session::{RestoreMark, Session},
    tab::{Location, Pending, SaveState, Tab, TabEvent},
};
use crate::{
    environment::Environment,
    format,
    settings::{SavedTab, Settings},
};

/// The app reads the changed files after this pause, because one command of Git can
/// change many files.
const CHANGE_DELAY: Duration = Duration::from_millis(100);
/// The app reads the changed files at the latest after this time. A build can change files
/// without a pause.
const LONGEST_CHANGE_DELAY: Duration = Duration::from_secs(1);
/// After this time, the window drew the documents of the last session, and the review read
/// them. A document that ends the app does it in this time.
const RESTORE_TIME: Duration = Duration::from_secs(5);
/// The advice after a rename or an undo that stopped before its last file.
const RESTORE_HELP: &str = "To restore all files, correct the problem, and select Edit > \
                            Undo Changes of Files";
/// The number of files that the list of files shows first.
const RECENT_LIMIT: usize = 20;
/// The dialog for the encoding shows this number of lines, so that two versions fit in it.
const PREVIEW_LINES: usize = 3;
/// The dialog for the encoding shows this number of characters of a line.
const PREVIEW_WIDTH: usize = 80;

/// A place in a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Target {
    /// The insertion point does not move.
    #[default]
    Unchanged,
    /// A range of bytes.
    Range(std::ops::Range<usize>),
    /// The name of a heading after the `#` of a link.
    Anchor(String),
}

/// The start of a file in one of its possible encodings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The encoding for the bytes that the user sees.
    pub known: KnownEncoding,
    pub text: SharedString,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceEvent {
    /// The folder, a document, or the list of documents changed.
    Changed,
    /// The index of the folder is new.
    Indexed,
    /// The window shows another document.
    Activated,
    /// A document closed because its file moved to the Trash. The window can show another
    /// document.
    Trashed,
    /// The document in the window sent an event.
    Document(TabEvent),
    /// The app did not open the documents of the last session, because they ended the last
    /// start.
    RestoreSkipped,
    /// A command changed files of the folder, or the user took the changes back.
    FilesChanged {
        title: SharedString,
        /// The reasons for the files that the app did not change.
        explanation: Option<SharedString>,
        /// Whether the undo takes back the changes of the command.
        can_undo: bool,
    },
    /// The bytes of a file do not decide its encoding, so the user has to select one.
    EncodingNeeded {
        path: PathBuf,
        /// The place that the user wanted to see.
        target: Target,
        previews: Vec<Preview>,
    },
    /// The app cannot do what the user asked for.
    Failed {
        title: SharedString,
        message: SharedString,
    },
}

pub struct Workspace {
    /// The folder that the user opened. Without a folder, the library has one file.
    folder: Option<PathBuf>,
    library: Option<Arc<Library>>,
    index: Option<Arc<Index>>,
    is_reading: bool,
    broken: Vec<BrokenLink>,
    tabs: Vec<OpenTab>,
    active: usize,
    /// The files that the user opened. The last one is the first.
    recent: Vec<Arc<Path>>,
    kept: Entity<Kept>,
    /// Cancels the reading of the folder before.
    control: Control,
    watcher: Option<FolderWatcher>,
    /// The changed files that the app did not read yet.
    changed: Vec<PathBuf>,
    /// The last command that changed files of the folder. Another folder removes it.
    last_change: Option<LastChange>,
    /// The commands that change files now.
    commands: Vec<FileCommand>,
    /// The renames that wait for a save.
    prepared: Vec<PreparedMove>,
    /// The number of all commands until now. The next command gets it as its `id`.
    command_count: usize,
    refresh: Task<()>,
    /// Reads the changed files if the changes have no pause.
    latest_refresh: Task<()>,
    /// Whether the app still reads the documents of the last session.
    is_restoring: bool,
    /// The session that the app did not open.
    skipped: Option<Session>,
    /// Keeps the mark until the documents are open.
    restore: Task<()>,
    _changes: Task<()>,
}

struct OpenTab {
    tab: Entity<Tab>,
    _events: Subscription,
}

impl EventEmitter<WorkspaceEvent> for Workspace {}

impl Workspace {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let path = Environment::get(cx).kept();
        let saved = Kept::read(&path).inspect_err(|error| log::warn!("{error}"));
        // Without the saved decisions, a write would remove them.
        let is_readable = saved.is_ok();
        let kept = cx.new(|_| saved.unwrap_or_default());
        if is_readable {
            cx.observe(&kept, move |_, kept, cx| {
                if let Err(error) = kept.read(cx).write(&path) {
                    log::warn!("{error}");
                }
            })
            .detach();
        }
        Self::forget_missing_files(cx);
        let (watcher, changes) = if Environment::get(cx).watches_files {
            Self::watch(cx)
        } else {
            (None, Task::ready(()))
        };
        Self {
            folder: None,
            library: None,
            index: None,
            is_reading: false,
            broken: Vec::new(),
            tabs: Vec::new(),
            active: 0,
            recent: Vec::new(),
            kept,
            control: Control::default(),
            watcher,
            changed: Vec::new(),
            last_change: None,
            commands: Vec::new(),
            prepared: Vec::new(),
            command_count: 0,
            refresh: Task::ready(()),
            latest_refresh: Task::ready(()),
            is_restoring: false,
            skipped: None,
            restore: Task::ready(()),
            _changes: changes,
        }
    }

    fn watch(cx: &mut Context<Self>) -> (Option<FolderWatcher>, Task<()>) {
        let (sender, mut changes) = mpsc::unbounded();
        let watcher = FolderWatcher::new(move |paths| {
            // The receiver exists until the window closes.
            let _ = sender.unbounded_send(paths);
        })
        .inspect_err(|error| log::warn!("The app cannot follow changes of files: {error}"));
        let task = cx.spawn(async move |this, cx| {
            while let Ok(paths) = changes.recv().await {
                let result = this.update(cx, |this, cx| this.files_changed(paths, cx));
                if result.is_err() {
                    return;
                }
            }
        });
        (watcher.ok(), task)
    }

    /// Removes the selected encodings of the files that are gone.
    fn forget_missing_files(cx: &Context<Self>) {
        let known = Settings::get(cx).encodings.iter();
        let mut paths: Vec<_> = known.map(|known| known.path.clone()).collect();
        // A network folder can need a long time.
        let searching = cx.background_spawn(async move {
            paths.retain(|path| matches!(path.try_exists(), Ok(false)));
            paths
        });
        cx.spawn(async move |_, cx| {
            let missing = searching.await;
            cx.update(|cx| {
                Settings::update(cx, |values| {
                    let encodings = &mut values.encodings;
                    encodings.retain(|known| !missing.contains(&known.path));
                });
            });
        })
        .detach();
    }

    /// Returns the encodings of the open files, and the ones that the user selected for the
    /// other files. Each one is valid only for the bytes that the app last read or wrote.
    fn encodings(&self, cx: &App) -> Encodings {
        let selected = Settings::get(cx).encodings.iter();
        let selected = selected.map(|selected| (selected.path.clone(), selected.known.clone()));
        let tabs = self.tabs().map(|tab| tab.read(cx));
        let open = tabs
            .filter(|tab| !tab.is_draft())
            .filter_map(|tab| Some((tab.path().to_owned(), tab.disk_encoding()?.clone())));
        // An open file replaces the older selection.
        selected.chain(open).collect()
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn index(&self) -> Option<&Arc<Index>> {
        self.index.as_ref()
    }

    /// Returns the folder of the index. Without an open folder, it is the one that contains
    /// the document.
    fn root(&self) -> Option<&Path> {
        self.index.as_ref().map(|index| index.root())
    }

    /// Returns whether the app reads a folder for the first time.
    pub fn is_reading(&self) -> bool {
        self.is_reading
    }

    pub fn broken_links(&self) -> &[BrokenLink] {
        &self.broken
    }

    pub fn tabs(&self) -> impl ExactSizeIterator<Item = &Entity<Tab>> {
        self.tabs.iter().map(|open| &open.tab)
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active(&self) -> Option<&Entity<Tab>> {
        self.tabs.get(self.active).map(|open| &open.tab)
    }

    pub fn recent(&self) -> &[Arc<Path>] {
        &self.recent
    }

    pub fn kept(&self) -> &Entity<Kept> {
        &self.kept
    }

    /// Returns the open document of a file.
    pub fn tab_of(&self, path: &Path, cx: &App) -> Option<usize> {
        self.tabs().position(|tab| tab.read(cx).path() == path)
    }

    /// Reads a folder. The open documents stay open.
    pub fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.read_library(folder, true, cx);
    }

    fn read_library(&mut self, path: PathBuf, is_folder: bool, cx: &mut Context<Self>) {
        self.control.cancel();
        self.control = Control::default();
        self.is_reading = is_folder;
        let control = self.control.clone();
        let encodings = self.encodings(cx);
        let reading = cx.background_spawn({
            let path = path.clone();
            async move { Library::open_as(&path, encodings, &control) }
        });
        cx.spawn(async move |this, cx| {
            let result = reading.await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| match result {
                Ok(library) => this.install(library, is_folder, cx),
                // Another folder replaced this one.
                Err(Error::Canceled) => {}
                Err(error) => {
                    this.is_reading = false;
                    this.fail(
                        format!("Stet cannot open {}", format::path(&path)),
                        &error,
                        cx,
                    );
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn install(&mut self, library: Library, is_folder: bool, cx: &mut Context<Self>) {
        let index = library.index();
        let root = index.root().to_owned();
        if self.root() != Some(&root) {
            self.last_change = None;
        }
        self.is_reading = false;
        self.library = Some(Arc::new(library));
        self.index = Some(index);
        self.broken.clear();
        self.folder = is_folder.then(|| root.clone());
        if is_folder {
            Settings::update(cx, |values| values.remember(&root));
        }
        self.follow(&root, is_folder);
        self.find_broken_links(cx);
        // The user can open or close a document while the app reads the folder.
        self.update_index(Vec::new(), cx);
        cx.emit(WorkspaceEvent::Changed);
        cx.emit(WorkspaceEvent::Indexed);
        cx.notify();
    }

    fn follow(&mut self, folder: &Path, includes_subfolders: bool) {
        if let Some(watcher) = &mut self.watcher
            && let Err(error) = watcher.watch(folder, includes_subfolders)
        {
            log::warn!("The app cannot follow {}: {error}", folder.display());
        }
    }

    /// Adds changes of the disk to the index and to the documents.
    pub fn files_changed(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let read_after = |delay| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |this: &mut Self, cx| this.read_changes(cx));
            })
        };
        if self.changed.is_empty() {
            self.latest_refresh = read_after(LONGEST_CHANGE_DELAY);
        }
        self.refresh = read_after(CHANGE_DELAY);
        self.changed.extend(paths);
    }

    /// Reads the folder and the files of all documents again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let roots = self.index.iter().map(|index| index.root().to_owned());
        let files = self.tabs().map(|tab| tab.read(cx).path().to_owned());
        self.changed = roots.chain(files).collect();
        self.read_changes(cx);
    }

    fn read_changes(&mut self, cx: &mut Context<Self>) {
        let changed = std::mem::take(&mut self.changed);
        if changed.is_empty() {
            return;
        }
        for tab in self.tabs() {
            let path = tab.read(cx).path().to_owned();
            // The change of a folder can contain the file.
            if changed.iter().any(|changed| path.starts_with(changed)) {
                tab.update(cx, |tab, cx| tab.check_file(cx));
            }
        }
        self.update_index(changed, cx);
    }

    /// Reads the changed files, and the files with another known encoding, into the index.
    fn update_index(&self, mut changed: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else {
            return;
        };
        changed.extend(library.set_encodings(self.encodings(cx)));
        if changed.is_empty() {
            return;
        }
        let control = self.control.clone();
        let updating = cx.background_spawn({
            let library = library.clone();
            async move { library.update(&changed, &control) }
        });
        cx.spawn(async move |this, cx| {
            let result = updating.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(true) => this.show_index(&library, cx),
                Ok(false) | Err(Error::Canceled) => {}
                Err(error) => {
                    this.fail("Stet cannot read the folder again", &error, cx);
                }
            });
        })
        .detach();
    }

    /// Shows the new index of a library, unless another folder replaced it.
    fn show_index(&mut self, library: &Arc<Library>, cx: &mut Context<Self>) {
        let current = self.library.as_ref();
        if current.is_some_and(|current| Arc::ptr_eq(current, library)) {
            self.index = Some(library.index());
            self.find_broken_links(cx);
            cx.emit(WorkspaceEvent::Indexed);
            cx.notify();
        }
    }

    fn find_broken_links(&self, cx: &mut Context<Self>) {
        let Some(index) = self.index.clone() else {
            return;
        };
        let control = self.control.clone();
        let searching = cx.background_spawn({
            let index = index.clone();
            async move { index.broken_links(&control) }
        });
        cx.spawn(async move |this, cx| {
            let Ok(broken) = searching.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let current = this.index.as_ref();
                if current.is_some_and(|current| Arc::ptr_eq(current, &index)) {
                    this.broken = broken;
                    cx.emit(WorkspaceEvent::Indexed);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Shows a file, and selects a place in it.
    pub fn open_file(
        &mut self,
        path: PathBuf,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_file(resolved(path), None, target, window, cx);
    }

    /// Shows a file in the encoding that the user selected, and remembers the encoding. If
    /// another application changed the file after the question, the app asks again.
    pub fn open_file_as(
        &mut self,
        path: PathBuf,
        known: KnownEncoding,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_file(path, Some(known), target, window, cx);
    }

    fn read_file(
        &mut self,
        path: PathBuf,
        answer: Option<KnownEncoding>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.tab_of(&path, cx) {
            self.activate(index, cx);
            self.show_target(target, window, cx);
            let tab = self.tabs[index].tab.clone();
            if let Some(known) = answer {
                Settings::update(cx, |values| values.select_encoding(&path, known.clone()));
                tab.update(cx, |tab, cx| tab.select_encoding(known, cx));
                self.update_index(Vec::new(), cx);
                self.save_session(cx);
            } else if matches!(tab.read(cx).state(), SaveState::Unreadable(_)) {
                tab.update(cx, Tab::try_again);
            }
            return;
        }
        let selected = Settings::get(cx).selected_encoding(&path).cloned();
        let reading = cx.background_spawn({
            let (path, answer) = (path.clone(), answer.clone());
            async move {
                // The remembered encoding belongs to no bytes here. The app then asks again
                // about an uncertain file, so the user can correct the selection.
                let earlier = selected.map(|known| KnownEncoding {
                    encoding: known.encoding,
                    ..KnownEncoding::default()
                });
                Contents::read_known(&path, answer.or(earlier).as_ref())
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = reading.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok((contents, known)) => {
                    // A second click can open the same file.
                    if this.tab_of(&path, cx).is_none() {
                        // Another application can write the file during the question.
                        if answer.as_ref() == Some(&known) {
                            let known = known.clone();
                            Settings::update(cx, |values| values.select_encoding(&path, known));
                        }
                        let location = Location::File(path.clone());
                        this.add(location, contents, Some(known), window, cx);
                    }
                    this.show_target(target, window, cx);
                    this.remember(&path);
                    this.follow_file(&path, cx);
                }
                Err(error) => this.explain_unreadable(path, target, &error, cx),
            });
        })
        .detach();
    }

    /// Asks for the encoding of a file, or shows why the app cannot open it.
    fn explain_unreadable(
        &self,
        path: PathBuf,
        target: Target,
        error: &Error,
        cx: &mut Context<Self>,
    ) {
        let Error::UncertainEncoding(encodings) = error else {
            let title = format!("Stet cannot open {}", format::name(&path));
            self.fail(title, error, cx);
            return;
        };
        let reading = cx.background_spawn({
            let (path, encodings) = (path.clone(), encodings.clone());
            async move { previews(&path, &encodings) }
        });
        cx.spawn(async move |this, cx| {
            let previews = reading.await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| match previews {
                Ok(previews) => cx.emit(WorkspaceEvent::EncodingNeeded {
                    path,
                    target,
                    previews,
                }),
                Err(error) => {
                    let title = format!("Stet cannot open {}", format::name(&path));
                    this.fail(title, &error, cx);
                }
            });
        })
        .detach();
    }

    /// Makes the links and the changes available for a file outside the folder.
    fn follow_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        let is_inside = self
            .folder
            .as_ref()
            .is_some_and(|folder| path.starts_with(folder));
        if is_inside {
            return;
        }
        if let Some(parent) = path.parent() {
            self.follow(parent, false);
        }
        if self.folder.is_none() && !self.is_reading {
            self.read_library(path.to_owned(), false, cx);
        }
    }

    fn remember(&mut self, path: &Path) {
        self.recent.retain(|known| **known != *path);
        self.recent.insert(0, Arc::from(path));
        self.recent.truncate(RECENT_LIMIT);
    }

    /// Creates a document without a file. `folder` is the place for its later file.
    pub fn new_document(
        &mut self,
        folder: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drafts = Environment::get(cx).drafts();
        let number = (1..)
            .find(|number| {
                let path = drafts.join(draft_file(*number));
                !path.exists() && self.tab_of(&path, cx).is_none()
            })
            .unwrap_or_default();
        let location = Location::Draft {
            path: drafts.join(draft_file(number)),
            name: draft_name(number).into(),
            folder: folder.or_else(|| self.folder.clone()),
        };
        let contents = Contents::new("", Settings::get(cx).new_format());
        self.add(location, contents, None, window, cx);
    }

    fn add(
        &mut self,
        location: Location,
        contents: Contents,
        disk: Option<KnownEncoding>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kept = self.kept.clone();
        let tab = cx.new(|cx| Tab::new(location, contents, disk, kept, window, cx));
        let events = cx.subscribe_in(&tab, window, |this, tab, event, window, cx| {
            this.handle(tab, event, window, cx);
        });
        let position = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        let open = OpenTab {
            tab,
            _events: events,
        };
        self.tabs.insert(position, open);
        self.activate(position, cx);
        self.update_index(Vec::new(), cx);
    }

    fn handle(
        &mut self,
        tab: &Entity<Tab>,
        event: &TabEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active() == Some(tab) {
            cx.emit(WorkspaceEvent::Document(event.clone()));
        }
        match event {
            TabEvent::Changed => cx.emit(WorkspaceEvent::Changed),
            TabEvent::EncodingChosen => Self::remember_encoding(tab, cx),
            TabEvent::Saved => {
                self.save_session(cx);
                let path = tab.read(cx).path().to_owned();
                // The text can replace a file with another encoding.
                if Settings::get(cx).selected_encoding(&path).is_some() {
                    Self::remember_encoding(tab, cx);
                }
                // The index also has to know a file if macOS reports no change.
                if !tab.read(cx).is_draft() {
                    self.files_changed(vec![path], cx);
                }
                cx.emit(WorkspaceEvent::Changed);
            }
            TabEvent::EncodingNeeded(encodings) => {
                let path = tab.read(cx).path().to_owned();
                let error = Error::UncertainEncoding(encodings.clone());
                self.explain_unreadable(path, Target::Unchanged, &error, cx);
            }
            TabEvent::OpenLink(link) => self.open_link(tab, link, window, cx),
            TabEvent::SelectionChanged | TabEvent::Scrolled | TabEvent::Analyzed => {}
        }
    }

    /// Remembers the encoding of a file for the time after its document closes.
    fn remember_encoding(tab: &Entity<Tab>, cx: &mut Context<Self>) {
        let tab = tab.read(cx);
        if tab.is_draft() {
            return;
        }
        let path = tab.path().to_owned();
        if let Some(known) = tab.disk_encoding().cloned() {
            Self::remember_known(&path, known, cx);
        }
    }

    fn remember_known(path: &Path, known: KnownEncoding, cx: &mut Context<Self>) {
        if Settings::get(cx).selected_encoding(path) != Some(&known) {
            Settings::update(cx, |values| values.select_encoding(path, known));
        }
    }

    /// Follows the files that a command of the app wrote. A document and a selection then
    /// belong to the new bytes.
    fn follow_changes(&self, writes: Vec<Write>, cx: &mut Context<Self>) {
        for write in &writes {
            if let Some(index) = self.tab_of(&write.path, cx) {
                self.tabs[index].tab.update(cx, |tab, _| {
                    tab.follow_change(&write.old, &write.new);
                });
            }
        }
        Settings::update(cx, |values| {
            for write in writes {
                // The encoding of an older version would make the new one uncertain.
                let is_known = values.selected_encoding(&write.path).is_some();
                if is_known || write.hides_encoding {
                    values.select_encoding(&write.path, write.new);
                }
            }
        });
        self.save_session(cx);
    }

    /// Shows the destination of a link in a document.
    pub fn open_link(
        &mut self,
        tab: &Entity<Tab>,
        link: &Link,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let from = tab.read(cx).path().to_owned();
        let Some(index) = self.index.clone() else {
            return;
        };
        match index.resolve(&from, link.kind, &link.target) {
            Destination::External(url) => match address(&url) {
                Some(url) => cx.open_url(&url),
                None => cx.emit(WorkspaceEvent::Failed {
                    title: "Stet does not open this link".into(),
                    message: format!(
                        "The address {url} can start an app. If you trust it, copy it to the \
                         app that opens it."
                    )
                    .into(),
                }),
            },
            Destination::File { path, anchor } => {
                if FileKind::of(&path) == FileKind::Markdown {
                    let target = anchor.map_or(Target::Unchanged, Target::Anchor);
                    self.open_file(path, target, window, cx);
                } else {
                    stet_macos::reveal_in_finder(&path);
                }
            }
            Destination::Folder(folder) => stet_macos::reveal_in_finder(&folder),
            Destination::Missing => cx.emit(WorkspaceEvent::Failed {
                title: "The link is broken".into(),
                message: format!("No file has the path {}. Change the link.", link.target).into(),
            }),
        }
    }

    /// Selects a place in the active document.
    pub fn show_target(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active().cloned() else {
            return;
        };
        let range = match target {
            Target::Unchanged => return,
            Target::Range(range) => range,
            Target::Anchor(anchor) => match tab.read(cx).page().position_of(&anchor) {
                Some(position) => position..position,
                None => return,
            },
        };
        let editor = tab.read(cx).editor().clone();
        editor.update(cx, |editor, cx| {
            // The file can be shorter than its version in the index.
            let text = editor.document().text();
            let limit = |position: usize| text.floor_char_boundary(position);
            let range = limit(range.start)..limit(range.end);
            editor.reveal(range, window, cx);
        });
    }

    pub fn activate(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if let Some(previous) = self.active().cloned()
            && index != self.active
        {
            previous.update(cx, |tab, cx| {
                tab.show_note(None, cx);
                if tab.pending(cx) == Pending::Save {
                    tab.save(cx);
                }
            });
        }
        self.active = index;
        let tab = self.tabs[index].tab.read(cx);
        if !tab.is_draft() {
            let path = tab.path().to_owned();
            self.remember(&path);
        }
        self.save_session(cx);
        cx.emit(WorkspaceEvent::Activated);
        cx.emit(WorkspaceEvent::Changed);
        cx.notify();
    }

    /// Moves a tab to another position. The active document stays active.
    pub fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let count = self.tabs.len();
        if from == to || from >= count || to >= count {
            return;
        }
        let moved = self.tabs.remove(from);
        self.tabs.insert(to, moved);
        self.active = match self.active {
            active if active == from => to,
            active if (from..=to).contains(&active) => active - 1,
            active if (to..from).contains(&active) => active + 1,
            active => active,
        };
        self.save_session(cx);
        cx.emit(WorkspaceEvent::Changed);
        cx.notify();
    }

    /// Returns whether an event can change what a view shows about the open document.
    pub fn is_about_document(event: &WorkspaceEvent) -> bool {
        match event {
            WorkspaceEvent::Activated | WorkspaceEvent::Trashed => true,
            WorkspaceEvent::Document(event) => *event != TabEvent::Scrolled,
            _ => false,
        }
    }

    /// Continues with another file for a document, and explains an error.
    pub fn save_as(
        &mut self,
        tab: &Entity<Tab>,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let path = resolved(path);
        if tab.read(cx).path() == path {
            tab.update(cx, Tab::save);
            return Task::ready(());
        }
        if self.tab_of(&path, cx).is_some() {
            cx.emit(WorkspaceEvent::Failed {
                title: format!("{} is open in another tab", format::name(&path)).into(),
                message: "Select another name, or close that document first.".into(),
            });
            return Task::ready(());
        }
        let saving = tab.update(cx, |tab, cx| tab.save_as(path.clone(), cx));
        cx.spawn(async move |this, cx| {
            let Ok(result) = saving.await else {
                return;
            };
            // The window can be closed.
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => this.follow_file(&path, cx),
                Err(error) => {
                    let title = format!("The text is not in {}", format::name(&path));
                    this.fail(title, &error, cx);
                }
            });
        })
    }

    /// Closes a document. The caller asks about changes that no file contains.
    pub fn close(&mut self, index: usize, cx: &mut Context<Self>) {
        self.close_for(WorkspaceEvent::Activated, index, cx);
    }

    /// Closes a document, and reports the reason.
    fn close_for(&mut self, reason: WorkspaceEvent, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let closed = self.tabs.remove(index).tab;
        closed.update(cx, Tab::discard_draft);
        if index < self.active || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.update_index(Vec::new(), cx);
        self.save_session(cx);
        cx.emit(reason);
        cx.emit(WorkspaceEvent::Changed);
        cx.notify();
    }

    /// Moves a file or a folder with its latest text to the Trash, and closes its
    /// documents.
    pub fn trash(&mut self, path: &Path, window: &Window, cx: &mut Context<Self>) {
        let (path, tabs) = (path.to_owned(), self.files_in(path, cx));
        let title = format!("Stet cannot move {} to the Trash", format::name(&path));
        after_save(tabs.clone(), window, cx, move |this, is_saved, _, cx| {
            if !is_saved {
                Self::explain_problem(title, &tabs, cx);
                return;
            }
            if let Err(message) = (Environment::get(cx).trash)(&path) {
                this.fail(title, &message, cx);
                return;
            }
            for tab in &tabs {
                let index = this.tabs().position(|open| open == tab);
                if let Some(index) = index {
                    this.close_for(WorkspaceEvent::Trashed, index, cx);
                }
            }
            this.files_changed(vec![path], cx);
        });
    }

    /// Gives a file another name, and changes the links to it.
    pub fn rename(&mut self, rename: Rename, window: &Window, cx: &mut Context<Self>) {
        let Rename { from, to, .. } = rename;
        let paths = (from.clone(), to.clone());
        self.move_file(paths, false, window, cx, move |library, saved| {
            rename_file(library, saved, &from, &to)
        });
    }

    /// Restores the name of a file, and the links to it.
    fn undo_rename(&mut self, renamed: Arc<Renamed>, window: &Window, cx: &mut Context<Self>) {
        let paths = (renamed.to.clone(), renamed.from.clone());
        self.move_file(paths, true, window, cx, move |_, _| renamed.undo());
    }

    /// Saves the documents, and then moves a file from one path to another with
    /// `operation`. The second argument of `operation` contains the saved files.
    fn move_file(
        &mut self,
        (from, to): (PathBuf, PathBuf),
        is_undo: bool,
        window: &Window,
        cx: &mut Context<Self>,
        operation: impl FnOnce(&Library, &[PathBuf]) -> Result<Renamed, RenameFailure> + Send + 'static,
    ) {
        let Some(library) = self.library.clone() else {
            return;
        };
        // Every document of the folder can have a new link that the plan does not contain.
        let tabs = self.files_in(library.index().root(), cx);
        let saving = tabs.clone();
        let start = move |this: &mut Self,
                          is_saved,
                          waiting: Vec<Waiting>,
                          cx: &mut Context<Self>| {
            if !is_saved {
                let title = format!("Stet cannot rename {}", format::name(&from));
                Self::explain_problem(title, &tabs, cx);
                for waiting in waiting {
                    // No file changed, and the end of the app also needs the save. The waiting
                    // command ends with its window.
                    let _ = waiting.send(true);
                }
                return;
            }
            let mut saved: Vec<PathBuf> = tabs
                .iter()
                .map(|tab| tab.read(cx).path().to_owned())
                .collect();
            // The save can change the encoding of a document.
            saved.extend(library.set_encodings(this.encodings(cx)));
            for tab in &tabs {
                tab.update(cx, Tab::hold);
            }
            let old = library.clone();
            // A stopped rename would leave links to the old name, so it ignores the control.
            this.start_command(
                move |_| {
                    let result = operation(&old, &saved);
                    let writes = Write::of_rename(&result);
                    (result, writes)
                },
                move |this, (result, writes), cx| {
                    let is_same_folder = this.root() == Some(library.index().root());
                    // A finished undo leaves nothing to take back.
                    let (state, error) = match result {
                        Ok(renamed) if is_undo => (Some((renamed, None)), None),
                        Ok(renamed) => (Some((renamed.clone(), Some(renamed))), None),
                        Err(failure) => {
                            let explanation = if is_same_folder && failure.partial.is_some() {
                                format!("{failure}. {RESTORE_HELP}")
                            } else {
                                failure.to_string()
                            };
                            let state = failure
                                .partial
                                .map(|partial| (partial.renamed, Some(partial.remaining)));
                            (state, Some(explanation))
                        }
                    };
                    let mut changed = vec![from.clone(), to.clone()];
                    let mut explanation = None;
                    if let Some((renamed, record)) = state {
                        explanation = explain_uncertain(&renamed.uncertain, true);
                        changed.extend(renamed.changes.into_iter().map(|change| change.path));
                        this.follow_move(&from, &to, cx);
                        this.follow_changes(writes, cx);
                        if is_same_folder {
                            this.last_change = record.map(Arc::new).map(LastChange::Rename);
                        }
                    }
                    for tab in tabs {
                        tab.update(cx, Tab::release);
                    }
                    this.show_index(&library, cx);
                    this.files_changed(changed, cx);
                    let can_undo = is_same_folder && !is_undo;
                    let (old, new) = (format::name(&from), format::name(&to));
                    let is_complete = error.is_none();
                    match error {
                        Some(error) => this.fail(format!("Stet cannot rename {old}"), &error, cx),
                        None if is_undo => {
                            this.report(format!("Restored the name {new}"), None, can_undo, cx);
                        }
                        None => {
                            let title = format!("Renamed {old} to {new}");
                            this.report(title, explanation, can_undo, cx);
                        }
                    }
                    is_complete
                },
                waiting,
                cx,
            );
        };
        self.prepare_move(saving, start, window, cx);
    }

    /// Changes the paths of the open documents and of the session after a move.
    fn follow_move(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        self.kept.update(cx, |kept, cx| {
            kept.rename(from, to);
            cx.notify();
        });
        Settings::update(cx, |values| values.move_encodings(from, to));
        for tab in self.tabs() {
            tab.update(cx, |tab, cx| tab.moved(from, to, cx));
        }
        self.save_session(cx);
    }

    /// Returns the open documents in a folder, or the open document of a file. A draft is
    /// not a file of the user.
    fn files_in(&self, path: &Path, cx: &App) -> Vec<Entity<Tab>> {
        self.tabs()
            .filter(|tab| {
                let tab = tab.read(cx);
                !tab.is_draft() && tab.path().starts_with(path)
            })
            .cloned()
            .collect()
    }

    /// Explains why the app cannot save one of the documents before a command.
    fn explain_problem(title: String, tabs: &[Entity<Tab>], cx: &mut Context<Self>) {
        let problem = tabs.iter().find_map(|tab| tab.read(cx).problem(cx));
        cx.emit(WorkspaceEvent::Failed {
            title: title.into(),
            message: problem.unwrap_or_default(),
        });
    }

    fn fail(
        &self,
        title: impl Into<SharedString>,
        error: &dyn std::fmt::Display,
        cx: &mut Context<Self>,
    ) {
        cx.emit(WorkspaceEvent::Failed {
            title: title.into(),
            message: error.to_string().into(),
        });
        cx.notify();
    }

    /// Saves the open documents for the next start of the app.
    ///
    /// The saved list does not change before its documents are open. If the app did not
    /// open them, the list stays until the user opens a document.
    pub fn save_session(&self, cx: &mut Context<Self>) {
        if self.is_restoring || (self.skipped.is_some() && self.tabs.is_empty()) {
            return;
        }
        let tabs = self
            .tabs()
            .map(|tab| {
                let tab = tab.read(cx);
                SavedTab {
                    path: tab.path().to_owned(),
                    is_draft: tab.is_draft(),
                    position: tab.editor().read(cx).document().selection().head,
                    // A draft without a file does not open again.
                    known: tab.disk_encoding().cloned().unwrap_or_default(),
                }
            })
            .collect();
        let (active, has_folder) = (self.active, self.folder.is_some());
        Settings::update(cx, |values| {
            values.tabs = tabs;
            values.active_tab = active;
            values.has_folder = has_folder;
        });
    }

    /// Opens the folder and the documents of the last session. A file that is gone does
    /// not open again.
    ///
    /// If the documents ended the last start, the app opens nothing and sends
    /// [`WorkspaceEvent::RestoreSkipped`].
    pub fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = Session::last(cx);
        if !RestoreMark::take(&Environment::get(cx).restore_mark()) {
            self.open_session(session, window, cx);
            return;
        }
        self.skipped = Some(session);
        cx.spawn(async move |this, cx| {
            // The window cannot show a message before it exists.
            let _ = this.update(cx, |_, cx| cx.emit(WorkspaceEvent::RestoreSkipped));
        })
        .detach();
    }

    /// Opens the documents that the app did not open at the start.
    pub fn open_skipped_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.skipped.take() {
            self.open_session(session, window, cx);
        }
    }

    fn open_session(&mut self, session: Session, window: &mut Window, cx: &mut Context<Self>) {
        let mark = RestoreMark::set(Environment::get(cx).restore_mark());
        self.is_restoring = true;
        if let Some(folder) = session.folder.clone() {
            self.open_folder(folder, cx);
        }
        let active = session.active.clone();
        let reading = cx.background_spawn(async move { session.read() });
        self.restore = cx.spawn_in(window, async move |this, cx| {
            let documents = reading.await;
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| {
                for (saved, contents) in documents {
                    match contents {
                        Ok((contents, known)) => {
                            this.restore_tab(contents, known, saved, window, cx);
                        }
                        Err(error) => {
                            let is_uncertain = matches!(error, Error::UncertainEncoding(_));
                            if is_uncertain && !saved.is_draft && saved.known.encoding.is_japanese()
                            {
                                // The folder has to leave out the file, also if the user does
                                // not answer the question.
                                Self::remember_known(&saved.path, saved.known, cx);
                                this.update_index(Vec::new(), cx);
                            }
                            let target = Target::Range(saved.position..saved.position);
                            this.explain_unreadable(saved.path, target, &error, cx);
                        }
                    }
                }
                this.is_restoring = false;
                if let Some(index) = active.and_then(|path| this.tab_of(&path, cx)) {
                    this.activate(index, cx);
                }
                this.save_session(cx);
            });
            loop {
                cx.background_executor().timer(RESTORE_TIME).await;
                if !this
                    .read_with(cx, |this, _| this.is_reading)
                    .unwrap_or(false)
                {
                    break;
                }
            }
            drop(mark);
        });
    }

    /// Removes the mark before the app ends in the normal way.
    pub fn end_session(&mut self, cx: &App) {
        self.restore = Task::ready(());
        // GPUI drops the ended task later, and macOS can end the process before that.
        RestoreMark::take(&Environment::get(cx).restore_mark());
    }

    fn restore_tab(
        &mut self,
        contents: Contents,
        known: KnownEncoding,
        saved: SavedTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tab_of(&saved.path, cx).is_some() {
            return;
        }
        let location = if saved.is_draft {
            Location::Draft {
                name: format::stem(&saved.path).into(),
                path: saved.path.clone(),
                folder: self.folder.clone(),
            }
        } else {
            Location::File(saved.path.clone())
        };
        self.add(location, contents, Some(known), window, cx);
        self.show_target(Target::Range(saved.position..saved.position), window, cx);
        if !saved.is_draft {
            self.follow_file(&saved.path, cx);
        }
    }
}

/// Returns the text of a file in each of the encodings.
fn previews(path: &Path, encodings: &[Encoding]) -> Result<Vec<Preview>, Error> {
    let previews = encodings.iter().map(|encoding| {
        let contents = Contents::read_as(path, Some(*encoding))?;
        // Lines with only Latin letters are the same in all encodings.
        let lines = contents.text().lines().filter(|line| !line.is_ascii());
        let lines = lines
            .take(PREVIEW_LINES)
            .map(|line| line.chars().take(PREVIEW_WIDTH).collect::<String>())
            .collect::<Vec<_>>();
        Ok(Preview {
            known: contents.known_encoding(path)?,
            text: lines.join("\n").into(),
        })
    });
    previews.collect()
}

/// Returns the address for another app, or `None` when it can start a program.
pub fn address(url: &str) -> Option<String> {
    // macOS cannot open an address without its kind, such as `//example.com`.
    export::safe_url(url).filter(|url| !url.starts_with("//"))
}

/// Returns a path without symbolic links, as the index and macOS report it. The file can
/// be new.
fn resolved(path: PathBuf) -> PathBuf {
    let resolved = path.canonicalize().ok().or_else(|| {
        let folder = path.parent()?.canonicalize().ok()?;
        Some(folder.join(path.file_name()?))
    });
    resolved.unwrap_or(path)
}

/// Renames a file, and changes the links to it. `saved` are the files that the app wrote
/// after the last update of the library.
fn rename_file(
    library: &Library,
    saved: &[PathBuf],
    from: &Path,
    to: &Path,
) -> Result<Renamed, RenameFailure> {
    let control = Control::default();
    let plan = library
        .update(saved, &control)
        .and_then(|_| library.index().rename(from, to, &control));
    plan.map_err(|error| RenameFailure {
        partial: None,
        error,
    })?
    .apply()
}

fn draft_file(number: usize) -> String {
    format!("{}.md", draft_name(number))
}

fn draft_name(number: usize) -> String {
    if number < 2 {
        "Untitled".to_owned()
    } else {
        format!("Untitled {number}")
    }
}

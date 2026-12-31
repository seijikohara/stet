//! An open document.

use std::{
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use futures_channel::oneshot;
use gpui_kit::{
    App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, Result, SharedString,
    Subscription, Task, WeakEntity, Window,
};
use stet_core::{
    Error,
    document::{Conflict, Contents, Edit, Encoding, Format, KnownEncoding, Replacement, Selection},
    library::Page,
    statistics::Statistics,
};
use stet_editor::{Command, Editor, EditorEvent, Mark, MarkKind};
use stet_review::{Rule, Severity, SpellingText};

use super::{
    analysis::{Analysis, Note, Options, analyze},
    change::TextChange,
    kept::Kept,
    spelling::Spelling,
};
use crate::{environment::Environment, settings::Settings, theme};

/// The pause of the keyboard before the review starts.
pub const REVIEW_DELAY: Duration = Duration::from_millis(400);
/// The pause of the keyboard before the app saves the document.
pub const SAVE_DELAY: Duration = Duration::from_secs(1);

/// The file of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// A file that the user knows.
    File(PathBuf),
    /// A file in the support folder. The document has no name yet.
    Draft {
        path: PathBuf,
        name: SharedString,
        /// The folder that the dialog for the name shows first.
        folder: Option<PathBuf>,
    },
}

/// The connection between a document and its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveState {
    /// The file is there. The document can have changes that it does not contain.
    Ready,
    /// The app writes or moves the file now.
    Saving,
    /// The app cannot write the file.
    Failed(SharedString),
    /// The encoding of the file does not have a character of the text.
    Unencodable(SharedString),
    /// The app cannot read the file any more, so it cannot compare the text with it.
    Unreadable(SharedString),
    /// Another application moved or deleted the file.
    Missing,
}

/// What has to happen before the app can drop a document without a loss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// The disk has the complete text.
    Nothing,
    /// The app writes the text without a question.
    Save,
    /// Only the user can decide what happens to the text.
    Decision,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabEvent {
    /// The text, the name, or the state of the file changed.
    Changed,
    SelectionChanged,
    /// The marks moved in the window.
    Scrolled,
    /// The review, the outline, or the statistics are new.
    Analyzed,
    /// The app wrote the file.
    Saved,
    /// The app has to remember the encoding of the file, for one of these reasons:
    ///
    /// - The user selected the encoding of the written file with [`Tab::convert_to_utf8`],
    ///   or the written bytes do not show it. The event [`TabEvent::Saved`] follows.
    /// - Another application changed the file, and only the encoding from before the change
    ///   shows that the new one is uncertain.
    EncodingChosen,
    /// The user has to select the encoding of the file, which another application changed.
    EncodingNeeded(Vec<Encoding>),
    /// The user clicked a link.
    OpenLink(stet_core::markdown::Link),
}

pub struct Tab {
    location: Location,
    editor: Entity<Editor>,
    /// The text for which all positions in this value are correct.
    text: String,
    state: SaveState,
    /// The encoding of the file for the bytes that the app last read or wrote. The first save
    /// of a draft creates the file.
    disk: Option<KnownEncoding>,
    /// Counts the finished saves. A result from the disk is out of date when the number
    /// changed.
    saves: usize,
    needs_save: bool,
    needs_check: bool,
    /// Whether the next comparison asks the user for an uncertain encoding.
    asks_encoding: bool,
    /// The write that runs now, and the contents that the file gets.
    writing: Option<(Contents, Task<Result<Written, Error>>)>,
    /// The new file that waits for the end of a write.
    next_file: Option<(PathBuf, oneshot::Sender<Result<(), Error>>)>,
    /// The commands that wait until the disk has the text.
    waiting: Vec<oneshot::Sender<bool>>,
    page: Arc<Page>,
    statistics: Statistics,
    notes: Vec<Note>,
    spelling: Spelling,
    /// The settings of the last review.
    options: Options,
    /// The note with an open card.
    open_note: Option<usize>,
    /// The results of the search in the document, and the index of the current one.
    search: (Vec<Range<usize>>, usize),
    kept: Entity<Kept>,
    review: Task<()>,
    autosave: Task<()>,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<TabEvent> for Tab {}

impl Tab {
    /// Shows a document. `disk` is the encoding of its file, or `None` without a file.
    pub fn new(
        location: Location,
        contents: Contents,
        disk: Option<KnownEncoding>,
        kept: Entity<Kept>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let style = theme::editor_style(cx);
        let folder = location.folder();
        let text = contents.text().to_owned();
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(style, window, cx);
            editor.open(contents, folder, cx);
            editor.set_clipboard(|copied, cx| {
                (Environment::get(cx).copy_html)(&copied.html, &copied.text);
            });
            editor
        });
        let subscriptions = [
            cx.subscribe(&editor, Self::handle),
            cx.observe(&editor, |this, _, cx| {
                // The comparison waits for the end of a save and for the input method.
                if this.needs_check && !this.is_composing(cx) {
                    this.check_file(cx);
                }
            }),
            cx.observe(&kept, |this, _, cx| {
                this.update_kept(cx);
                this.update_marks(cx);
                cx.emit(TabEvent::Analyzed);
                cx.notify();
            }),
            cx.observe_global::<Settings>(|this, cx| {
                let style = theme::editor_style(cx);
                this.editor
                    .update(cx, |editor, cx| editor.set_style(style, cx));
                this.update_marks(cx);
                let options = Options::new(Settings::get(cx));
                if this.options != options {
                    this.options = options;
                    this.analyze_after(Duration::ZERO, cx);
                }
                cx.notify();
            }),
        ];
        let page = Page::new(location.path(), &text, editor.read(cx).markdown());
        let mut tab = Self {
            location,
            editor,
            text,
            state: SaveState::Ready,
            disk,
            saves: 0,
            needs_save: false,
            needs_check: false,
            asks_encoding: false,
            writing: None,
            next_file: None,
            waiting: Vec::new(),
            page: Arc::new(page),
            statistics: Statistics::default(),
            notes: Vec::new(),
            spelling: Spelling::default(),
            options: Options::new(Settings::get(cx)),
            open_note: None,
            search: (Vec::new(), 0),
            kept,
            review: Task::ready(()),
            autosave: Task::ready(()),
            _subscriptions: subscriptions,
        };
        tab.analyze_after(Duration::ZERO, cx);
        tab
    }

    pub fn location(&self) -> &Location {
        &self.location
    }

    /// Returns the file, which is a draft for a document without a name.
    pub fn path(&self) -> &Path {
        self.location.path()
    }

    /// Returns the name for the title bar.
    pub fn name(&self) -> SharedString {
        match &self.location {
            Location::File(path) => crate::format::name(path).into(),
            Location::Draft { name, .. } => name.clone(),
        }
    }

    pub fn is_draft(&self) -> bool {
        matches!(self.location, Location::Draft { .. })
    }

    pub fn editor(&self) -> &Entity<Editor> {
        &self.editor
    }

    pub fn state(&self) -> &SaveState {
        &self.state
    }

    /// Returns the encoding and the line break for the next save.
    pub fn format(&self, cx: &App) -> Format {
        self.editor.read(cx).document().format()
    }

    /// Returns the encoding of the file for the bytes that the app last read or wrote. The
    /// result is `None` without a file.
    pub fn disk_encoding(&self) -> Option<&KnownEncoding> {
        self.disk.as_ref()
    }

    /// Returns whether a file exists.
    fn has_file(&self) -> bool {
        self.disk.is_some()
    }

    /// Returns the places where another application changed the same text.
    pub fn conflicts<'a>(&self, cx: &'a App) -> &'a [Conflict] {
        self.editor.read(cx).document().conflicts()
    }

    /// Returns the outline and the links. The value can be one review behind the text.
    pub fn page(&self) -> &Arc<Page> {
        &self.page
    }

    pub fn statistics(&self) -> Statistics {
        self.statistics
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Returns the index of the note with an open card.
    pub fn open_note(&self) -> Option<usize> {
        self.open_note
    }

    /// Returns the results of the search in the document, and the index of the current one.
    /// After a change of the text, the index has no result when the current one is gone.
    pub fn search(&self) -> (&[Range<usize>], usize) {
        (&self.search.0, self.search.1)
    }

    /// Returns whether the file that the user knows does not contain the text.
    pub fn is_modified(&self, cx: &App) -> bool {
        if self.is_draft() {
            !self.editor.read(cx).document().text().is_empty()
        } else {
            self.differs_from_disk(cx)
        }
    }

    /// Returns whether the disk does not contain the complete text.
    pub fn is_unsaved(&self, cx: &App) -> bool {
        // After another application changed the file, the app compares the text with it before
        // the next save.
        self.state == SaveState::Saving || self.needs_save || self.differs_from_disk(cx)
    }

    fn differs_from_disk(&self, cx: &App) -> bool {
        let document = self.editor.read(cx).document();
        // A new draft has no file before its first letter.
        let is_new = self.is_draft() && !self.has_file() && document.text().is_empty();
        let has_problem = !matches!(self.state, SaveState::Ready | SaveState::Saving);
        !is_new
            && (!self.has_file()
                || has_problem
                || !document.conflicts().is_empty()
                || document.is_modified())
    }

    /// Returns what has to happen before the app can drop the document. All commands that
    /// close, move, or delete a document use this answer.
    pub fn pending(&self, cx: &App) -> Pending {
        if !self.is_unsaved(cx) {
            Pending::Nothing
        } else if self.saves_automatically(cx)
            && matches!(self.state, SaveState::Ready | SaveState::Saving)
        {
            Pending::Save
        } else {
            Pending::Decision
        }
    }

    /// Explains why the app cannot save the text without a decision of the user.
    pub fn problem(&self, cx: &App) -> Option<SharedString> {
        let name = self.name();
        match &self.state {
            _ if !self.conflicts(cx).is_empty() => Some(
                format!(
                    "Another application changed the same text in {name}. Select a version in \
                     the document first."
                )
                .into(),
            ),
            SaveState::Failed(error)
            | SaveState::Unencodable(error)
            | SaveState::Unreadable(error) => Some(error.clone()),
            SaveState::Missing => Some(
                format!("The file of {name} is gone. Create it again, or close the document.")
                    .into(),
            ),
            SaveState::Ready | SaveState::Saving => None,
        }
    }

    /// Returns whether the app may write the text by itself.
    fn saves_automatically(&self, cx: &App) -> bool {
        (self.is_draft() || Settings::get(cx).saves_automatically) && self.can_save(cx)
    }

    fn handle(&mut self, _: Entity<Editor>, event: &EditorEvent, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Changed => self.text_changed(cx),
            EditorEvent::SelectionChanged => {
                let caret = self.editor.read(cx).document().selection().head;
                let is_outside = |index: usize| {
                    let range = &self.notes[index].finding.range;
                    !(range.start..=range.end).contains(&caret)
                };
                if self.open_note.is_some_and(is_outside) {
                    self.open_note = None;
                }
                cx.emit(TabEvent::SelectionChanged);
            }
            EditorEvent::Scrolled => cx.emit(TabEvent::Scrolled),
            EditorEvent::OpenLink(link) => cx.emit(TabEvent::OpenLink(link.clone())),
            EditorEvent::ShowMark(index) => {
                // The marks of the search come after the notes.
                if let Some(note) = self.visible_notes(cx).get(*index).copied() {
                    self.show_note(Some(note), cx);
                }
            }
        }
        cx.notify();
    }

    fn text_changed(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).document().text().to_owned();
        if text == self.text {
            return;
        }
        let change = TextChange::between(&self.text, &text);
        let open = self
            .open_note
            .map(|index| self.notes[index].decision.clone());
        self.notes = self
            .notes
            .iter()
            .filter_map(|note| note.after(&change))
            .collect();
        self.open_note = self.position_of(open.as_ref());
        let (results, current) = &self.search;
        let moved = |range| change.outside(range);
        let current = results.get(*current).and_then(moved);
        let results: Vec<_> = results.iter().filter_map(moved).collect();
        let current = results
            .iter()
            .position(|range| Some(range) == current.as_ref());
        let current = current.unwrap_or(results.len());
        self.search = (results, current);
        self.text = text;
        self.update_marks(cx);
        self.analyze_after(REVIEW_DELAY, cx);
        self.autosave = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            // The document can be closed.
            let _ = this.update(cx, Self::save_automatically);
        });
        cx.emit(TabEvent::Changed);
    }

    /// Reads the text again after a pause. A new call replaces the previous one.
    fn analyze_after(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.review = cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let Ok(analysis) = this.update(cx, |this, cx| {
                let path = this.path().to_owned();
                let text = this.text.clone();
                let markdown = this.editor.read(cx).markdown().clone();
                let options = this.options.clone();
                cx.background_spawn(async move { analyze(&path, &text, &markdown, &options) })
            }) else {
                return;
            };
            let mut analysis = analysis.await;
            let texts = std::mem::take(&mut analysis.spelling);
            // The document can be closed.
            let _ = this.update(cx, |this, cx| {
                this.spelling.retain(&texts);
                this.finish_analysis(analysis, cx);
            });
            let _ = Self::check_spelling(&this, &texts, cx).await;
        });
    }

    /// Asks macOS for the unknown words, and shows them after each answer. The next change
    /// of the text ends the function.
    async fn check_spelling(
        this: &WeakEntity<Self>,
        texts: &[SpellingText],
        cx: &mut AsyncApp,
    ) -> Result<()> {
        while let Some(request) = this.update(cx, |this, _| this.spelling.next_request(texts))? {
            let (sender, answer) = oneshot::channel();
            cx.update(|cx| {
                let finish = move |found| {
                    // The review can start again before the answer.
                    let _ = sender.send(found);
                };
                (Environment::get(cx).check_spelling)(&request.text, Box::new(finish));
            });
            let found = answer.await?;
            this.update(cx, |this, _| this.spelling.record(request, found))?;
            this.update(cx, |this, cx| this.show_spelling(texts, cx))?;
        }
        this.update(cx, |this, cx| this.show_spelling(texts, cx))
    }

    /// Replaces the findings of the spelling checker.
    fn show_spelling(&mut self, texts: &[SpellingText], cx: &mut Context<Self>) {
        let findings = self.spelling.findings(texts, self.options.glossary());
        let markdown = self.editor.read(cx).markdown();
        let new: Vec<_> = findings
            .into_iter()
            .map(|(finding, language)| Note {
                language: Some(language),
                ..Note::new(finding, &self.text, markdown)
            })
            .collect();
        let old = self.notes.iter().filter(|note| is_spelling(note));
        if old.eq(new.iter()) {
            return;
        }
        let mut notes = self.notes.clone();
        notes.retain(|note| !is_spelling(note));
        notes.extend(new);
        self.set_notes(notes, cx);
        cx.emit(TabEvent::Analyzed);
        cx.notify();
    }

    /// Shows other notes. An open card stays open if its note stays.
    fn set_notes(&mut self, mut notes: Vec<Note>, cx: &mut Context<Self>) {
        let open = self
            .open_note
            .map(|index| self.notes[index].decision.clone());
        notes.sort_by_key(|note| {
            let finding = &note.finding;
            (finding.range.start, finding.range.end, finding.rule)
        });
        self.notes = notes;
        self.open_note = self.position_of(open.as_ref());
        self.update_kept(cx);
        self.update_marks(cx);
    }

    fn finish_analysis(&mut self, analysis: Analysis, cx: &mut Context<Self>) {
        self.page = analysis.page;
        self.statistics = analysis.statistics;
        let mut notes = analysis.notes;
        // The answer of macOS arrives later. The marks of the words stay until then.
        if self.options.checks_spelling() {
            notes.extend(self.notes.iter().filter(|note| is_spelling(note)).cloned());
        }
        self.set_notes(notes, cx);
        cx.emit(TabEvent::Analyzed);
        cx.notify();
    }

    fn position_of(&self, decision: Option<&super::kept::Decision>) -> Option<usize> {
        let decision = decision?;
        self.notes
            .iter()
            .position(|note| note.decision == *decision)
    }

    fn update_kept(&mut self, cx: &mut Context<Self>) {
        let kept = self.kept.read(cx);
        for note in &mut self.notes {
            note.is_kept = kept.contains(self.location.path(), &note.decision);
        }
    }

    /// Returns the notes with a mark in the text.
    pub fn visible_notes(&self, cx: &App) -> Vec<usize> {
        if Settings::get(cx).shows_review {
            (0..self.notes.len()).collect()
        } else {
            Vec::new()
        }
    }

    fn update_marks(&mut self, cx: &mut Context<Self>) {
        let notes = self.visible_notes(cx).into_iter().map(|index| {
            let note = &self.notes[index];
            Mark {
                range: note.finding.range.clone(),
                kind: match note.finding.severity {
                    _ if note.is_kept => MarkKind::Kept,
                    Severity::Suggestion => MarkKind::Suggestion,
                    Severity::Warning => MarkKind::Warning,
                },
            }
        });
        let results = self.search.0.iter().enumerate().map(|(index, range)| Mark {
            range: range.clone(),
            kind: if index == self.search.1 {
                MarkKind::CurrentSearchResult
            } else {
                MarkKind::SearchResult
            },
        });
        let marks = notes.chain(results).collect();
        self.editor
            .update(cx, |editor, cx| editor.set_marks(marks, cx));
    }

    /// Opens the card of a note, or closes the card.
    pub fn show_note(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.open_note = index.filter(|index| *index < self.notes.len());
        if let Some(index) = self.open_note {
            self.suggest(index, cx);
        }
        cx.emit(TabEvent::Scrolled);
        cx.notify();
    }

    /// Adds the suggestions of macOS to the notes with the same unknown word. macOS needs
    /// some milliseconds for a new word, so the app asks only for the word that the user
    /// reads.
    pub fn suggest(&mut self, index: usize, cx: &App) {
        let note = &self.notes[index];
        let word = &self.text[note.finding.range.clone()];
        let Some(language) = note.language.clone() else {
            return;
        };
        let guess = Environment::get(cx).guess_words;
        let guesses = self.spelling.guesses(word, &language, guess);
        for note in &mut self.notes {
            let is_same = note.language.as_ref() == Some(&language)
                && self.text[note.finding.range.clone()] == *word;
            if is_same && note.finding.replacements.is_empty() {
                note.finding.suggest(guesses);
            }
        }
    }

    /// Replaces the text of a note with one of its replacements.
    pub fn apply_note(
        &mut self,
        index: usize,
        replacement: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let note = self.notes.get(index);
        let Some(new) = note.and_then(|note| note.finding.replacements.get(replacement)) else {
            return;
        };
        let (range, text) = (new.range.clone(), new.text.clone());
        self.open_note = None;
        self.replace(range, &text, window, cx);
    }

    /// Decides to keep the text of a note, or takes the decision back.
    pub fn keep_note(&mut self, index: usize, is_kept: bool, cx: &mut Context<Self>) {
        let Some(note) = self.notes.get(index) else {
            return;
        };
        let (path, decision) = (self.path().to_owned(), note.decision.clone());
        self.open_note = None;
        self.kept.update(cx, |kept, cx| {
            kept.set(&path, &decision, is_kept);
            cx.notify();
        });
    }

    /// Marks the results of a search in the text.
    pub fn set_search(
        &mut self,
        results: Vec<Range<usize>>,
        current: usize,
        cx: &mut Context<Self>,
    ) {
        // The results belong to the latest text.
        self.text_changed(cx);
        if self.search != (results.clone(), current) {
            self.search = (results, current);
            self.update_marks(cx);
        }
    }

    /// Changes a range of the document in one step.
    pub fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edit = Edit {
            selection: Selection::caret(range.start + text.len()),
            replacements: vec![Replacement::new(range, text)],
        };
        self.apply(edit, window, cx);
    }

    /// Changes the document in one step.
    pub fn apply(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.edit(Command::Apply(edit), window, cx);
        });
    }

    /// Selects one of the two versions of a conflict.
    pub fn resolve_conflict(
        &mut self,
        index: usize,
        uses_theirs: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.update(cx, |editor, cx| {
            editor.resolve_conflict(index, uses_theirs, window, cx);
        });
        if !uses_theirs {
            self.save_automatically(cx);
        }
        cx.notify();
    }

    fn save_automatically(&mut self, cx: &mut Context<Self>) {
        if self.saves_automatically(cx) {
            self.save(cx);
        }
    }

    /// Writes the text to the file. The event [`TabEvent::Saved`] confirms the result.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        if self.state == SaveState::Saving {
            self.needs_save = true;
            return;
        }
        let document = self.editor.read(cx).document();
        if self.has_file() && !document.is_modified() && self.state == SaveState::Ready {
            return;
        }
        let contents = document.contents();
        let expected = self.has_file().then(|| document.saved_contents());
        let path = self.path().to_owned();
        let must_exist = self.has_file() && self.state != SaveState::Missing;
        self.state = SaveState::Saving;
        let (sender, written) = oneshot::channel();
        let writing = cx.background_spawn({
            let contents = contents.clone();
            async move {
                let result = write(&path, &contents, expected.as_ref(), must_exist);
                // The document can be closed.
                let _ = sender.send(());
                result
            }
        });
        self.writing = Some((contents, writing));
        cx.spawn(async move |this, cx| {
            // The document can be closed.
            let _ = written.await;
            let _ = this.update(cx, |this, cx| this.finish_save(cx));
        })
        .detach();
        cx.notify();
    }

    /// Writes the text before the function returns. Only the end of the app needs this
    /// function, because macOS does not wait for a task.
    ///
    /// The text stays unsaved after an error, while the app moves the file, and when
    /// another application changed the file. A write that does not end before `deadline`
    /// continues, and the state stays [`SaveState::Saving`].
    pub fn save_now(&mut self, deadline: Instant, cx: &mut Context<Self>) {
        // The first round can end a write with an older text.
        for _ in 0..2 {
            if self.pending(cx) == Pending::Save {
                self.save(cx);
                self.finish_save_before(deadline, cx);
            }
        }
    }

    /// Writes the text for a command before the function returns, also if the app does not
    /// save automatically. The limits are the same as for [`Tab::save_now`]. Returns
    /// whether the disk has all of the text.
    pub(super) fn saved_before(&mut self, deadline: Instant, cx: &mut Context<Self>) -> bool {
        for _ in 0..2 {
            if self.is_unsaved(cx) && self.can_save(cx) {
                self.save(cx);
                self.finish_save_before(deadline, cx);
            }
        }
        !self.is_unsaved(cx)
    }

    /// Returns whether a save needs no decision. Only the user decides a conflict, and
    /// whether a deleted file exists again.
    fn can_save(&self, cx: &App) -> bool {
        self.conflicts(cx).is_empty() && self.state != SaveState::Missing
    }

    /// Repeats the operation that failed.
    pub fn try_again(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, SaveState::Unreadable(_)) {
            self.asks_encoding = true;
            self.check_file(cx);
        } else {
            self.save(cx);
        }
    }

    /// Reads the file again in the encoding that the user selected.
    pub fn select_encoding(&mut self, known: KnownEncoding, cx: &mut Context<Self>) {
        self.disk = Some(known);
        self.check_file(cx);
    }

    /// Records that a command of the app replaced the file with the encoding `old`. Another
    /// encoding belongs to a later version of the file.
    pub fn follow_change(&mut self, old: &KnownEncoding, new: &KnownEncoding) {
        if self.disk.as_ref() == Some(old) {
            self.disk = Some(new.clone());
        }
    }

    /// Selects UTF-8 for the file. The function writes the file if the app saves
    /// automatically, and after a save that the old encoding prevented.
    pub fn convert_to_utf8(&mut self, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.convert_to_utf8(cx));
        if matches!(self.state, SaveState::Unencodable(_)) || self.saves_automatically(cx) {
            self.save(cx);
        }
        cx.emit(TabEvent::Changed);
        cx.notify();
    }

    /// Writes the text after a question. The text replaces the version of another
    /// application, and the app creates a deleted file again.
    pub fn save_own_version(&mut self, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.use_own_versions(cx));
        self.save(cx);
    }

    /// Writes the text. The result tells whether the disk has all of it in the end.
    ///
    /// Use [`after_save`](super::after_save) for a command that drops the document.
    pub(super) fn saved(&mut self, cx: &mut Context<Self>) -> oneshot::Receiver<bool> {
        if self.can_save(cx) {
            self.save(cx);
        }
        self.settled(cx)
    }

    /// Waits until the app does not write the file.
    fn settled(&mut self, cx: &mut Context<Self>) -> oneshot::Receiver<bool> {
        let (sender, receiver) = oneshot::channel();
        self.waiting.push(sender);
        self.answer(cx);
        receiver
    }

    /// Informs the waiting commands after the last step of a save.
    fn answer(&mut self, cx: &App) {
        if self.state == SaveState::Saving || self.needs_save || self.next_file.is_some() {
            return;
        }
        let is_saved = !self.is_unsaved(cx);
        for command in self.waiting.drain(..) {
            // The command ends with its window.
            let _ = command.send(is_saved);
        }
    }

    /// Records the result of the write that ended.
    fn finish_save(&mut self, cx: &mut Context<Self>) {
        // `save_now` can be faster than the task that waits for the end of the write.
        if let Some((contents, writing)) = self.writing.take() {
            let result = cx.foreground_executor().block_on(writing);
            self.record_save(contents, result, cx);
        }
    }

    /// Waits for the end of the write until `deadline`, and records the result.
    fn finish_save_before(&mut self, deadline: Instant, cx: &mut Context<Self>) {
        let Some((contents, mut writing)) = self.writing.take() else {
            return;
        };
        let limit = deadline.saturating_duration_since(cx.background_executor().now());
        let executor = cx.foreground_executor();
        match executor.block_with_timeout(limit, &mut writing).ok() {
            Some(result) => self.record_save(contents, result, cx),
            // The task that waits for the end of the write records the result later.
            None => self.writing = Some((contents, writing)),
        }
    }

    fn record_save(
        &mut self,
        contents: Contents,
        result: Result<Written, Error>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(Written::Complete(encoding)) => self.confirm_save(contents, encoding, cx),
            Ok(Written::Missing) => {
                self.state = SaveState::Missing;
                self.needs_save = false;
            }
            Err(Error::ChangedOnDisk(_)) => {
                self.state = SaveState::Ready;
                self.needs_save = true;
                self.needs_check = true;
            }
            Err(error @ Error::Unencodable { .. }) => {
                self.state = SaveState::Unencodable(error.to_string().into());
                self.needs_save = false;
            }
            Err(error) => {
                log::warn!("{error}");
                self.state = SaveState::Failed(error.to_string().into());
                self.needs_save = false;
            }
        }
        self.finish_write(cx);
    }

    /// Records that the file has these contents.
    fn confirm_save(
        &mut self,
        contents: Contents,
        encoding: WrittenEncoding,
        cx: &mut Context<Self>,
    ) {
        self.state = SaveState::Ready;
        let WrittenEncoding { known, is_hidden } = encoding;
        let old = self.editor.read(cx).document().saved_format().encoding;
        if known.encoding != old || is_hidden {
            cx.emit(TabEvent::EncodingChosen);
        }
        self.disk = Some(known);
        self.editor
            .update(cx, |editor, cx| editor.mark_saved(contents, cx));
        // The user can type during a write. A waiting command needs the complete text.
        self.needs_save |= !self.waiting.is_empty();
        cx.emit(TabEvent::Saved);
    }

    /// Continues with the work that waited for the end of a write.
    fn finish_write(&mut self, cx: &mut Context<Self>) {
        self.saves += 1;
        if let Some((path, sender)) = self.next_file.take() {
            self.write_new_file(path, sender, cx);
        } else if std::mem::take(&mut self.needs_check) {
            // The comparison saves the text after it.
            self.check_file(cx);
        } else if std::mem::take(&mut self.needs_save) {
            self.save(cx);
        }
        self.answer(cx);
        cx.emit(TabEvent::Changed);
        cx.notify();
    }

    /// Compares the document with its file, and adds the changes of other applications.
    pub fn check_file(&mut self, cx: &mut Context<Self>) {
        self.needs_check = self.state == SaveState::Saving;
        if !self.has_file() || self.needs_check {
            return;
        }
        let saves = self.saves;
        let path = self.path().to_owned();
        let known = self.disk.clone();
        let reading =
            cx.background_spawn(async move { Contents::read_known(&path, known.as_ref()) });
        cx.spawn(async move |this, cx| {
            let result = reading.await;
            let _ = this.update(cx, |this, cx| {
                if this.saves != saves || this.state == SaveState::Saving {
                    // The app wrote the file during the comparison.
                    this.check_file(cx);
                } else {
                    this.finish_check(result, cx);
                }
            });
        })
        .detach();
    }

    /// Returns whether an input method has text that the user did not confirm.
    fn is_composing(&self, cx: &App) -> bool {
        self.editor.read(cx).document().marked().is_some()
    }

    fn finish_check(
        &mut self,
        result: Result<(Contents, KnownEncoding), Error>,
        cx: &mut Context<Self>,
    ) {
        let asks_encoding = std::mem::take(&mut self.asks_encoding);
        match result {
            // The input method would insert its text again after a merge.
            Ok(_) if self.is_composing(cx) => self.needs_check = true,
            Ok((disk, known)) => {
                self.disk = Some(known);
                if matches!(self.state, SaveState::Missing | SaveState::Unreadable(_)) {
                    self.state = SaveState::Ready;
                    self.needs_save |= self.saves_automatically(cx);
                }
                let saved = self.editor.read(cx).document().saved_contents();
                // The same bytes have another text in another encoding.
                if disk != saved || disk.format.encoding != saved.format.encoding {
                    self.editor.update(cx, |editor, cx| editor.merge(disk, cx));
                }
                if std::mem::take(&mut self.needs_save) && self.conflicts(cx).is_empty() {
                    self.save(cx);
                }
            }
            Err(Error::Read { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                self.state = SaveState::Missing;
                self.needs_save = false;
            }
            Err(error) => {
                self.state = SaveState::Unreadable(error.to_string().into());
                self.needs_save = false;
                if let Error::UncertainEncoding(encodings) = error {
                    let known = self.disk.as_ref();
                    if known.is_some_and(|known| known.encoding.is_japanese()) {
                        cx.emit(TabEvent::EncodingChosen);
                    }
                    if asks_encoding {
                        cx.emit(TabEvent::EncodingNeeded(encodings));
                    }
                }
            }
        }
        self.answer(cx);
        cx.emit(TabEvent::Changed);
        cx.notify();
    }

    /// Continues with another file. The file does not exist, or the user agreed to
    /// replace it.
    ///
    /// The document keeps its old file until the new one is complete. After an error,
    /// the document stays as it was.
    pub fn save_as(
        &mut self,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<Result<(), Error>> {
        let (sender, receiver) = oneshot::channel();
        if self.state == SaveState::Saving {
            self.next_file = Some((path, sender));
        } else {
            self.write_new_file(path, sender, cx);
        }
        receiver
    }

    fn write_new_file(
        &mut self,
        path: PathBuf,
        sender: oneshot::Sender<Result<(), Error>>,
        cx: &mut Context<Self>,
    ) {
        let contents = self.editor.read(cx).document().contents();
        let previous = std::mem::replace(&mut self.state, SaveState::Saving);
        let writing = cx.background_spawn({
            let (path, contents) = (path.clone(), contents.clone());
            async move { write_file(&path, &contents, None) }
        });
        cx.spawn(async move |this, cx| {
            let result = writing.await;
            let _ = this.update(cx, |this, cx| {
                let result = match result {
                    Ok(encoding) => {
                        this.set_file(path, cx);
                        this.confirm_save(contents, encoding, cx);
                        Ok(())
                    }
                    Err(error) => {
                        this.state = previous;
                        Err(error)
                    }
                };
                this.finish_write(cx);
                // The window can be closed.
                let _ = sender.send(result);
            });
        })
        .detach();
        cx.notify();
    }

    fn set_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.location, Location::File(path));
        self.kept.update(cx, |kept, cx| {
            kept.rename(old.path(), self.location.path());
            cx.notify();
        });
        if let Location::Draft { path, .. } = old {
            remove_draft(&path);
        }
    }

    /// Deletes the file of a draft that the user does not keep.
    pub fn discard_draft(&mut self, cx: &mut Context<Self>) {
        let Location::Draft { path, .. } = self.location.clone() else {
            return;
        };
        self.autosave = Task::ready(());
        if self.state != SaveState::Saving {
            remove_draft(&path);
            return;
        }
        // The write would create the file again.
        let (this, settled) = (cx.entity(), self.settled(cx));
        cx.spawn(async move |_, _| {
            let _ = settled.await;
            drop(this);
            remove_draft(&path);
        })
        .detach();
    }

    /// Stops the access to the file while the app moves it. The user can continue to type.
    /// [`Tab::release`] ends the pause.
    pub fn hold(&mut self, cx: &mut Context<Self>) {
        self.state = SaveState::Saving;
        cx.notify();
    }

    /// Continues with the work that waited for the move.
    pub fn release(&mut self, cx: &mut Context<Self>) {
        self.state = SaveState::Ready;
        self.finish_write(cx);
    }

    /// Follows the file to its new path.
    pub fn moved(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        if let Location::File(path) = &mut self.location
            && let Ok(rest) = path.strip_prefix(from)
        {
            *path = if rest.as_os_str().is_empty() {
                to.to_owned()
            } else {
                to.join(rest)
            };
            cx.emit(TabEvent::Changed);
            cx.notify();
        }
    }
}

fn is_spelling(note: &Note) -> bool {
    note.finding.rule == Rule::Spelling
}

impl Location {
    pub fn path(&self) -> &Path {
        match self {
            Self::File(path) | Self::Draft { path, .. } => path,
        }
    }

    /// Returns the folder that the relative links start in.
    fn folder(&self) -> Option<PathBuf> {
        match self {
            Self::File(path) => path.parent().map(Path::to_owned),
            Self::Draft { folder, .. } => folder.clone(),
        }
    }
}

/// The result of a save without an error.
enum Written {
    Complete(WrittenEncoding),
    /// The file is gone. The user decides whether the app creates it again.
    Missing,
}

/// The encoding of a file that the app wrote.
struct WrittenEncoding {
    known: KnownEncoding,
    /// The result of [`Contents::hides_encoding`].
    is_hidden: bool,
}

fn write(
    path: &Path,
    contents: &Contents,
    expected: Option<&Contents>,
    must_exist: bool,
) -> Result<Written, Error> {
    if must_exist && !path.exists() {
        return Ok(Written::Missing);
    }
    write_file(path, contents, expected).map(Written::Complete)
}

/// Writes a file, and creates its folder. Returns the encoding for the new bytes.
fn write_file(
    path: &Path,
    contents: &Contents,
    expected: Option<&Contents>,
) -> Result<WrittenEncoding, Error> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|source| Error::Write {
            path: path.to_owned(),
            source,
        })?;
    }
    contents.write(path, expected)?;
    Ok(WrittenEncoding {
        known: contents.known_encoding(path)?,
        is_hidden: contents.hides_encoding(),
    })
}

/// Deletes a draft. A draft that never had text has no file.
fn remove_draft(path: &Path) {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            log::warn!("Cannot delete the draft {}: {error}", path.display());
        }
        _ => {}
    }
}

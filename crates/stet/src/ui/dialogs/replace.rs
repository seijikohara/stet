//! The dialog that replaces text in the documents of the folder, and shows their new lines.

use std::{collections::HashSet, path::Path, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, HighlightStyle, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window,
    component::{
        ActiveTheme as _, Disableable as _, StyledExt as _, WindowExt as _,
        button::Button,
        checkbox::Checkbox,
        dialog::DialogEntrance,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use stet_core::{
    Control, Error,
    library::{FileReplacement, SearchQuery},
};

use super::{Perform, WIDTH, footer};
use crate::{
    format,
    model::Workspace,
    theme::BODY,
    ui::{
        elements::{button_caption, caption, emphasized, focus_field},
        list::{self, ListState, Rows},
        notices,
    },
};

/// The pause of the keyboard before the app searches for the lines.
const PLAN_DELAY: Duration = Duration::from_millis(120);
const LIST_HEIGHT: f32 = 252.;
/// The reason for a replacement that does not start.
const STILL_CHANGING: &str = "Another command still changes files. Wait for the end of the command, and click Replace again.";

/// A row of the list. The numbers are the indexes of the file and of its line.
#[derive(Clone, Copy, Debug)]
enum Row {
    File(usize),
    Line(usize, usize),
}

/// The new text, and the lines that it changes.
struct ReplaceForm {
    workspace: Entity<Workspace>,
    query: SearchQuery,
    input: Entity<InputState>,
    /// The changes for the current text. An empty error means that the app still searches
    /// for them.
    plan: Result<Vec<FileReplacement>, SharedString>,
    /// The files that keep their text.
    excluded: HashSet<Arc<Path>>,
    rows: Vec<Row>,
    list: ListState,
    /// Cancels the search for the text before.
    control: Control,
    task: Task<()>,
    _subscription: Subscription,
}

impl ReplaceForm {
    fn new(
        workspace: Entity<Workspace>,
        query: SearchQuery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Replace with"));
        let mut form = Self {
            _subscription: cx.subscribe(&input, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.search(PLAN_DELAY, cx);
                }
            }),
            workspace,
            query,
            input,
            plan: Err(SharedString::default()),
            excluded: HashSet::new(),
            rows: Vec::new(),
            list: ListState::new(cx),
            control: Control::default(),
            task: Task::ready(()),
        };
        form.search(Duration::ZERO, cx);
        form
    }

    fn search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.control.cancel();
        self.control = Control::default();
        self.set_plan(Err(SharedString::default()), cx);
        let workspace = self.workspace.read(cx);
        let Some(index) = workspace.index().cloned() else {
            return;
        };
        let unsaved = workspace.unsaved_contents(cx);
        let (query, control) = (self.query.clone(), self.control.clone());
        let template = self.input.read(cx).value();
        self.task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let searching =
                cx.background_spawn(
                    async move { index.replace(&query, &template, &unsaved, &control) },
                );
            let plan = match searching.await {
                Ok(plan) => Ok(plan),
                Err(Error::Canceled) => return,
                Err(error) => Err(error.to_string().into()),
            };
            // The user can close the dialog.
            let _ = this.update(cx, |this, cx| this.set_plan(plan, cx));
        });
    }

    fn set_plan(
        &mut self,
        plan: Result<Vec<FileReplacement>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        let files = plan.iter().flatten().enumerate();
        self.rows = files
            .flat_map(|(index, file)| {
                let lines = (0..file.excerpts.len()).map(move |line| Row::Line(index, line));
                std::iter::once(Row::File(index)).chain(lines)
            })
            .collect();
        self.plan = plan;
        self.list.cursor = None;
        cx.notify();
    }

    fn files(&self) -> &[FileReplacement] {
        self.plan.as_deref().unwrap_or_default()
    }

    fn is_included(&self, file: usize) -> bool {
        !self.excluded.contains(&self.files()[file].path)
    }

    /// Returns the files that change.
    fn included(&self) -> impl Iterator<Item = &FileReplacement> {
        let files = self.files().iter();
        files.filter(|file| !self.excluded.contains(&file.path))
    }

    fn toggle(&mut self, file: usize, cx: &mut Context<Self>) {
        let path = self.files()[file].path.clone();
        if !self.excluded.remove(&path) {
            self.excluded.insert(path);
        }
        cx.notify();
    }

    fn name(&self, file: usize, cx: &App) -> String {
        let path = &self.files()[file].path;
        let index = self.workspace.read(cx).index();
        index.map_or_else(|| format::path(path), |index| index.relative(path))
    }

    fn status(&self, cx: &App) -> String {
        let count: usize = self.included().map(|file| file.replacements.len()).sum();
        let effect = if self.input.read(cx).value().is_empty() {
            "removes"
        } else {
            "replaces"
        };
        format!(
            "Stet {effect} {} in {}. Clear a document to keep its text.",
            format::count(count, "match"),
            format::count(self.included().count(), "document")
        )
    }
}

impl Rows for ReplaceForm {
    const LABEL: &'static str = "Changes";

    fn list(&self) -> &ListState {
        &self.list
    }

    fn list_mut(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn len(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn label(&self, index: usize, cx: &App) -> SharedString {
        match self.rows[index] {
            Row::File(file) => {
                let state = if self.is_included(file) {
                    "selected"
                } else {
                    "not selected"
                };
                let count = self.files()[file].replacements.len();
                let count = format::count(count, "match");
                format!("{}, {count}, {state}", self.name(file, cx))
            }
            Row::Line(file, line) => {
                let excerpt = &self.files()[file].excerpts[line];
                format!("Line {}: {}", excerpt.line, excerpt.text)
            }
        }
        .into()
    }

    fn render_row(&self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row = h_flex()
            .size_full()
            .min_w_0()
            .gap_2()
            .px_1p5()
            .text_size(BODY);
        match self.rows[index] {
            Row::File(file) => row
                // The row handles the pointer and the keyboard.
                .child(
                    Checkbox::new(("file", file))
                        .checked(self.is_included(file))
                        .tab_stop(false),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_medium()
                        .child(self.name(file, cx)),
                )
                .child(button_caption(
                    format::digits(self.files()[file].replacements.len()),
                    cx,
                ))
                .into_any_element(),
            Row::Line(file, line) => {
                let is_included = self.is_included(file);
                let style = HighlightStyle {
                    background_color: Some(crate::theme::search(cx)),
                    color: Some(cx.theme().foreground),
                    ..HighlightStyle::default()
                };
                let excerpt = &self.files()[file].excerpts[line];
                row.pl_8()
                    .when(!is_included, |this| this.opacity(0.5))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(emphasized(excerpt, style)),
                    )
                    .into_any_element()
            }
        }
    }

    fn activate(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        let (Row::File(file) | Row::Line(file, _)) = self.rows[index];
        self.toggle(file, cx);
    }
}

impl Render for ReplaceForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let explanation = match &self.plan {
            Ok(files) if files.is_empty() => caption("The text needs no change.", cx),
            Ok(_) => caption(self.status(cx), cx),
            Err(problem) if problem.is_empty() => caption("Searching the folder…", cx),
            Err(problem) => caption(problem.clone(), cx).text_color(cx.theme().red),
        };
        let (radius, background) = (cx.theme().radius, cx.theme().muted);
        v_flex()
            .gap_3()
            .child(Input::new(&self.input).aria_label("Replace with"))
            .child(explanation)
            .child(
                v_flex()
                    .h(px(LIST_HEIGHT))
                    .py_1()
                    .rounded(radius)
                    .bg(background)
                    .child(list::render(self, "changes", window, cx)),
            )
    }
}

/// Asks for the text that replaces the results of a search in the folder.
pub fn open(workspace: &Entity<Workspace>, query: SearchQuery, window: &mut Window, cx: &mut App) {
    let title = format!("Replace “{}” in the folder", query.text);
    let form = cx.new(|cx| ReplaceForm::new(workspace.clone(), query, window, cx));
    let input = form.read(cx).input.clone();
    let accepted = form.clone();
    let replace: Perform = Rc::new(move |window, cx| {
        accepted.update(cx, |form, cx| {
            let files: Vec<_> = form.included().cloned().collect();
            if files.is_empty() {
                return false;
            }
            // The app knows the encodings of the written files only after the end of a command.
            if form.workspace.read(cx).is_changing_files() {
                notices::inform(STILL_CHANGING, window, cx);
                return false;
            }
            let query = form.query.clone();
            form.workspace.update(cx, |workspace, cx| {
                workspace.replace_in_folder(files, query, window, cx);
            });
            true
        })
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let is_ready = form.read(cx).included().next().is_some();
        let (keyed, on_key) = (form.clone(), replace.clone());
        dialog
            .title(title.clone())
            .w(px(WIDTH))
            .entrance(DialogEntrance::FadeSlide)
            .child(form.clone())
            .on_ok(move |_, window, cx| {
                // The Return key that opened the dialog must not remove all matches.
                let is_empty = keyed.read(cx).input.read(cx).value().is_empty();
                !is_empty && on_key(window, cx)
            })
            .footer(footer(
                None,
                Button::new("replace").label("Replace").disabled(!is_ready),
                replace.clone(),
            ))
    });
    // The dialog takes the focus when it appears for the first time.
    window.defer(cx, move |window, cx| {
        focus_field(&input, 0..0, window, cx);
    });
}

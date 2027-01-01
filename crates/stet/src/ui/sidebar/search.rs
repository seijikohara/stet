//! The search in all documents of the folder.

use std::{collections::HashSet, path::Path, sync::Arc, time::Duration};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, HighlightStyle, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
};
use stet_core::{
    Control, Error,
    library::{Excerpt, SearchQuery, SearchResults},
};

use crate::{
    actions::{ShowProblems, dispatch},
    assets::IconName,
    format,
    model::{Workspace, WorkspaceEvent, workspace::Target},
    theme::BODY,
    ui::{
        dialogs,
        elements::{button_caption, caption, emphasized, empty, focus_field, quiet_icon},
        find,
        list::{self, ListState, Rows},
    },
};

/// The pause of the keyboard before the search starts.
const SEARCH_DELAY: Duration = Duration::from_millis(120);
/// More results do not help the user to find a place.
const RESULT_LIMIT: usize = 1000;

#[derive(Clone, Debug)]
enum Row {
    File { path: Arc<Path>, count: usize },
    Result { path: Arc<Path>, excerpt: Excerpt },
}

pub struct Search {
    workspace: Entity<Workspace>,
    input: Entity<InputState>,
    query: SearchQuery,
    list: ListState,
    results: Option<Result<SearchResults, SharedString>>,
    closed: HashSet<Arc<Path>>,
    rows: Vec<Row>,
    /// Cancels the search for the text before.
    control: Control,
    task: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl Search {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search the folder"));
        let subscriptions = [
            cx.subscribe_in(
                &input,
                window,
                |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        this.query.text = input.read(cx).value().to_string();
                        this.closed.clear();
                        this.search(cx);
                    }
                    InputEvent::PressEnter { .. } => {
                        if !this.rows.is_empty() {
                            this.list.select(1);
                            this.list.focus.focus(window, cx);
                        }
                    }
                    InputEvent::Focus | InputEvent::Blur => {}
                },
            ),
            cx.subscribe(&workspace, |this, _, event, cx| {
                if *event == WorkspaceEvent::Indexed {
                    this.search(cx);
                }
            }),
        ];
        Self {
            workspace,
            input,
            query: SearchQuery::default(),
            list: ListState::new(cx),
            results: None,
            closed: HashSet::new(),
            rows: Vec::new(),
            control: Control::default(),
            task: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    /// Moves the keyboard to the search field.
    pub fn start(&self, window: &mut Window, cx: &mut App) {
        focus_field(&self.input, 0..self.query.text.len(), window, cx);
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        self.control.cancel();
        self.control = Control::default();
        let index = self.workspace.read(cx).index().cloned();
        let Some(index) = index.filter(|_| !self.query.text.is_empty()) else {
            self.task = Task::ready(());
            self.finish(None, cx);
            return;
        };
        let (query, control) = (self.query.clone(), self.control.clone());
        self.task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            let searching =
                cx.background_spawn(async move { index.search(&query, RESULT_LIMIT, &control) });
            let result = match searching.await {
                Ok(results) => Ok(results),
                Err(Error::Canceled) => return,
                Err(error) => Err(SharedString::from(error.to_string())),
            };
            // The window can be closed.
            let _ = this.update(cx, |this, cx| this.finish(Some(result), cx));
        });
    }

    fn finish(
        &mut self,
        results: Option<Result<SearchResults, SharedString>>,
        cx: &mut Context<Self>,
    ) {
        self.results = results;
        self.list.cursor = None;
        self.update_rows(cx);
    }

    fn update_rows(&mut self, cx: &mut Context<Self>) {
        self.rows.clear();
        if let Some(Ok(results)) = &self.results {
            for file in &results.files {
                self.rows.push(Row::File {
                    path: file.path.clone(),
                    count: file.excerpts.len(),
                });
                if !self.closed.contains(&file.path) {
                    self.rows
                        .extend(file.excerpts.iter().map(|excerpt| Row::Result {
                            path: file.path.clone(),
                            excerpt: excerpt.clone(),
                        }));
                }
            }
        }
        cx.notify();
    }

    fn status(&self) -> Option<String> {
        let Some(Ok(results)) = &self.results else {
            return None;
        };
        let count: usize = results.files.iter().map(|file| file.excerpts.len()).sum();
        Some(if results.is_complete {
            format!(
                "{} in {}",
                format::count(count, "line"),
                format::count(results.files.len(), "document")
            )
        } else {
            format!("The first {}", format::count(count, "line"))
        })
    }

    /// Returns how many documents the search left out, because it does not know their
    /// encoding.
    fn omission(&self, cx: &App) -> Option<String> {
        let Some(Ok(_)) = &self.results else {
            return None;
        };
        let problems = self.workspace.read(cx).index()?.problems().iter();
        let count = problems.filter(|problem| problem.is_uncertain()).count();
        let owner = if count == 1 { "its" } else { "their" };
        (count > 0).then(|| {
            format!(
                "Stet did not search {}, because {owner} encoding is uncertain.",
                format::count(count, "document")
            )
        })
    }
}

impl Rows for Search {
    const LABEL: &'static str = "Results";

    fn list(&self) -> &ListState {
        &self.list
    }

    fn list_mut(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn len(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn is_expanded(&self, index: usize) -> Option<bool> {
        match &self.rows[index] {
            Row::File { path, .. } => Some(!self.closed.contains(path)),
            Row::Result { .. } => None,
        }
    }

    fn label(&self, index: usize, _: &App) -> SharedString {
        match &self.rows[index] {
            Row::File { path, count } => {
                format!("{}, {}", format::name(path), format::count(*count, "line"))
            }
            Row::Result { excerpt, .. } => format!("Line {}: {}", excerpt.line, excerpt.text),
        }
        .into()
    }

    // macOS does not get the state of `aria_expanded`.
    fn description(&self, index: usize, _: &App) -> Option<SharedString> {
        let is_open = self.is_expanded(index)?;
        Some(if is_open { "Expanded" } else { "Collapsed" }.into())
    }

    fn render_row(&self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row = h_flex()
            .size_full()
            .min_w_0()
            .gap_1p5()
            .px_1p5()
            .text_size(BODY);
        match &self.rows[index] {
            Row::File { path, count } => {
                let icon = if self.closed.contains(path) {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                };
                row.child(quiet_icon(icon, cx).xsmall().flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_medium()
                            .child(format::name(path)),
                    )
                    .child(button_caption(format::digits(*count), cx).flex_none())
                    .into_any_element()
            }
            Row::Result { excerpt, .. } => {
                let style = HighlightStyle {
                    background_color: Some(crate::theme::search(cx)),
                    color: Some(cx.theme().foreground),
                    ..HighlightStyle::default()
                };
                row.pl_6()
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

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.rows[index].clone() {
            Row::File { path, .. } => {
                if !self.closed.remove(&path) {
                    self.closed.insert(path);
                }
                self.update_rows(cx);
            }
            Row::Result { path, excerpt } => {
                let first = excerpt.matches.first().cloned().unwrap_or_default();
                let range = excerpt.start + first.start..excerpt.start + first.end;
                self.workspace.update(cx, |workspace, cx| {
                    workspace.open_file(path.to_path_buf(), Target::Range(range), window, cx);
                });
            }
        }
    }
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let options = find::options(
            &self.query,
            |this: &mut Self, toggle, _, cx| {
                toggle(&mut this.query);
                this.search(cx);
            },
            cx,
        );
        let content = match &self.results {
            Some(Err(error)) => Some(empty(
                IconName::CircleAlert,
                "The expression is not valid",
                error.clone(),
            )),
            Some(Ok(results)) if results.files.is_empty() => Some(empty(
                IconName::Search,
                "No results",
                "Change the text, or turn off an option of the search.",
            )),
            Some(Ok(_)) => None,
            None => Some(empty(
                IconName::Search,
                "Search the folder",
                "Type a word to find it in all documents.",
            )),
        };
        v_flex()
            .size_full()
            .child(
                v_flex()
                    .flex_none()
                    .px_2()
                    .pb_1()
                    .gap_1()
                    .child(
                        Input::new(&self.input)
                            .small()
                            .aria_label("Search the folder")
                            .suffix(options),
                    )
                    .children(self.status().map(|status| {
                        let has_results = !self.rows.is_empty();
                        h_flex()
                            .justify_between()
                            .child(caption(status, cx).px_2().py_0p5())
                            .children(has_results.then(|| {
                                let replace = cx.listener(|this, _, window, cx| {
                                    let query = this.query.clone();
                                    dialogs::replace::open(&this.workspace, query, window, cx);
                                });
                                Button::new("replace-in-folder")
                                    .ghost()
                                    .xsmall()
                                    .label("Replace…")
                                    .on_click(replace)
                            }))
                    }))
                    .children(self.omission(cx).map(|omission| {
                        // The label of a button has one line, and the sidebar is narrow.
                        let text = button_caption(omission.clone(), cx)
                            .w_full()
                            .whitespace_normal();
                        Button::new("uncertain-documents")
                            .ghost()
                            .xsmall()
                            .w_full()
                            .h_auto()
                            .px_2()
                            .py_0p5()
                            .accessibility_label(omission)
                            .child(text)
                            .on_click(dispatch(ShowProblems))
                    })),
            )
            .child(match content {
                Some(explanation) => explanation.into_any_element(),
                None => list::render(self, "results", window, cx).into_any_element(),
            })
    }
}

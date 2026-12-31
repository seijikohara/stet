//! The findings of the review in the document.

use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _, button::Button, empty::EmptyContent,
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
};

use crate::{
    actions::{ToggleReview, dispatch},
    assets::IconName,
    format,
    model::{Note, NoteKind, Tab, Workspace},
    settings::Settings,
    theme::{BODY, CAPTION},
    ui::{
        card::keep_words,
        document::show_note,
        elements::{caption, choice_focus, empty, with_arrow_keys},
        list::{self, ListState, Rows, TALL_ROW_HEIGHT},
        margin,
    },
};

/// The findings that the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    Kind(NoteKind),
    /// The places that the user decided to keep.
    Kept,
}

impl Filter {
    fn contains(filter: Option<Self>, note: &Note) -> bool {
        match filter {
            None => !note.is_kept,
            Some(Self::Kind(kind)) => !note.is_kept && note.kind() == kind,
            Some(Self::Kept) => note.is_kept,
        }
    }
}

pub struct Review {
    workspace: Entity<Workspace>,
    list: ListState,
    filters_focus: FocusHandle,
    filter: Option<Filter>,
    /// The positions of the visible findings.
    rows: Vec<usize>,
    _subscriptions: [Subscription; 2],
}

impl Review {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.subscribe(&workspace, |this, _, event, cx| {
                if matches!(
                    event,
                    crate::model::WorkspaceEvent::Activated
                        | crate::model::WorkspaceEvent::Document(_)
                ) {
                    this.update(cx);
                }
            }),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
        ];
        Self {
            workspace,
            list: ListState::new(cx),
            filters_focus: choice_focus(cx),
            filter: None,
            rows: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    fn tab<'a>(&self, cx: &'a App) -> Option<&'a Entity<Tab>> {
        self.workspace.read(cx).active()
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let notes = self.tab(cx).map(|tab| tab.read(cx).notes());
        let notes = notes.unwrap_or_default();
        // An empty filter would hide all other findings.
        if self.filter.is_some_and(|filter| {
            !notes
                .iter()
                .any(|note| Filter::contains(Some(filter), note))
        }) {
            self.filter = None;
        }
        self.rows = notes
            .iter()
            .enumerate()
            .filter(|(_, note)| Filter::contains(self.filter, note))
            .map(|(index, _)| index)
            .collect();
        if let Some(open) = self.tab(cx).and_then(|tab| tab.read(cx).open_note())
            && let Some(row) = self.rows.iter().position(|index| *index == open)
            && self.list.cursor != Some(row)
        {
            self.list.select(row);
        }
        cx.notify();
    }

    fn select(&mut self, filter: Option<Filter>, cx: &mut Context<Self>) {
        self.filter = filter;
        self.list.cursor = None;
        self.update(cx);
    }

    fn render_filters(
        &self,
        notes: &[Note],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let has_focus = self.filters_focus.is_focused(window);
        let mark = crate::theme::mark(cx);
        let count = |filter| {
            notes
                .iter()
                .filter(|note| Filter::contains(filter, note))
                .count()
        };
        let kinds = NoteKind::ALL.map(|kind| (Some(Filter::Kind(kind)), kind.label()));
        let filters = std::iter::once((None, "All"))
            .chain(kinds)
            .chain([(Some(Filter::Kept), "Kept")])
            .map(|(filter, label)| (filter, label, count(filter)))
            .filter(|(filter, _, count)| *count > 0 || filter.is_none())
            .collect::<Vec<_>>();
        let choices = filters.iter().map(|(filter, ..)| *filter).collect();
        let chips = filters.into_iter().map(|(filter, label, count)| {
            let is_selected = self.filter == filter;
            h_flex()
                .id(label)
                .test_support()
                .role(Role::RadioButton)
                .aria_label(format!("{label}, {count}"))
                .aria_selected(is_selected)
                .h_6()
                .px_2()
                .gap_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(match (is_selected, has_focus) {
                    (true, true) => theme.ring,
                    (true, false) => mark,
                    (false, _) => theme.border,
                })
                .text_size(CAPTION)
                .when(!is_selected, |this| {
                    this.text_color(theme.muted_foreground)
                        .hover(|this| this.bg(theme.list_hover))
                })
                .child(label)
                .child(format::digits(count))
                .on_click(cx.listener(move |this, _, _, cx| this.select(filter, cx)))
        });
        let group = h_flex()
            .id("filters")
            .role(Role::RadioGroup)
            .aria_label("Kinds of findings")
            .flex_none()
            .flex_wrap()
            .px_3()
            .pb_2()
            .gap_1()
            .children(chips);
        let view = cx.entity();
        let on_select = move |filter, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| this.select(filter, cx));
        };
        with_arrow_keys(group, &self.filters_focus, choices, self.filter, on_select)
    }
}

/// Returns the text of a finding in one line.
fn quote(tab: &Tab, note: &Note, cx: &App) -> String {
    let text = tab.editor().read(cx).document().text();
    let quote = text.get(note.finding.range.clone()).unwrap_or_default();
    quote.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Rows for Review {
    const LABEL: &'static str = "Findings";
    const HEIGHT: f32 = TALL_ROW_HEIGHT;

    fn list(&self) -> &ListState {
        &self.list
    }

    fn list_mut(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn len(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn is_current(&self, index: usize, cx: &App) -> bool {
        let open = self.tab(cx).and_then(|tab| tab.read(cx).open_note());
        open == Some(self.rows[index])
    }

    fn label(&self, index: usize, cx: &App) -> SharedString {
        let note = self
            .tab(cx)
            .and_then(|tab| tab.read(cx).notes().get(self.rows[index]));
        note.map(|note| note.finding.reason.clone().into())
            .unwrap_or_default()
    }

    fn render_row(&self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let position = self.rows[index];
        let Some(tab) = self.tab(cx).cloned() else {
            return div().into_any_element();
        };
        let state = tab.read(cx);
        let Some(note) = state.notes().get(position) else {
            return div().into_any_element();
        };
        let is_kept = note.is_kept;
        let (keep_label, keep_tooltip) = keep_words(is_kept);
        // The keyboard has shortcuts for the buttons, so the list stays one stop of the Tab
        // key.
        let apply = (note.finding.replacements.len() == 1 && !is_kept).then(|| {
            let tab = tab.clone();
            Button::new(("apply-row", index))
                .outline()
                .xsmall()
                .tab_stop(false)
                .label("Apply")
                .tooltip("Change the text")
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    tab.update(cx, |tab, cx| tab.apply_note(position, 0, window, cx));
                })
        });
        let buttons = h_flex()
            .flex_none()
            .gap_1()
            .invisible()
            .group_hover("row", |this| this.visible())
            .when(self.is_current(index, cx), |this| this.visible())
            .children(apply)
            .child(
                Button::new(("keep-row", index))
                    .outline()
                    .xsmall()
                    .tab_stop(false)
                    .label(keep_label)
                    .tooltip(keep_tooltip)
                    .on_click({
                        let tab = tab.clone();
                        move |_, _, cx| {
                            cx.stop_propagation();
                            tab.update(cx, |tab, cx| tab.keep_note(position, !is_kept, cx));
                        }
                    }),
            );
        h_flex()
            .size_full()
            .min_w_0()
            .gap_1p5()
            .px_1p5()
            .child(margin::mark(note.kind(), margin::color(is_kept, cx)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(BODY)
                                    .font_medium()
                                    .child(quote(state, note, cx)),
                            )
                            .child(buttons),
                    )
                    .child(caption(note.finding.reason.clone(), cx).truncate()),
            )
            .into_any_element()
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tab(cx).cloned() {
            show_note(&tab, self.rows[index], window, cx);
        }
    }
}

impl Render for Review {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !Settings::get(cx).shows_review {
            return empty(
                IconName::SpellCheck,
                "The review is off",
                "The document shows no marks.",
            )
            .content(
                EmptyContent::new().child(
                    Button::new("show-review")
                        .outline()
                        .small()
                        .label("Show the marks")
                        .on_click(dispatch(ToggleReview)),
                ),
            )
            .into_any_element();
        }
        let notes = self.tab(cx).map(|tab| tab.read(cx).notes().to_vec());
        let notes = notes.unwrap_or_default();
        if notes.is_empty() {
            return empty(
                IconName::Check,
                "No findings",
                "The review has nothing to improve in this document.",
            )
            .into_any_element();
        }
        v_flex()
            .size_full()
            .child(self.render_filters(&notes, window, cx))
            .child(if self.rows.is_empty() {
                empty(
                    IconName::Check,
                    "No open findings",
                    "You decided to keep all marked places.",
                )
                .into_any_element()
            } else {
                list::render(self, "findings", window, cx).into_any_element()
            })
            .into_any_element()
    }
}

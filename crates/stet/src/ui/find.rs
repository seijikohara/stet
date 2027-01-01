//! The search in the document and the replacement of its results, above the text.

use std::ops::Range;

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
        button::Button,
        h_flex,
        input::{self, Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use stet_core::{
    document::Selection,
    library::{Pattern, SearchQuery},
};
use stet_editor::{Command, Run};

use super::elements::{button_caption, focus_field, icon_button};
use crate::{
    actions::{Dismiss, FIND_CONTEXT, FindNext, FindPrevious, WINDOW_CONTEXT, dispatch},
    assets::IconName,
    format,
    model::{Tab, TabEvent},
    theme::CAPTION,
};

const FIELD_WIDTH: f32 = 320.;
/// The height of the search with the field for the new text.
const HEIGHT_WITH_REPLACEMENT: f32 = 72.;

/// The user closed the search.
#[derive(Clone, Copy, Debug)]
pub struct Closed;

/// The last replacement. A later change of the text or of a field ends it.
struct Replaced {
    /// The number of replaced results, for a replacement of all results.
    total: Option<usize>,
    /// The text of the document after the replacement.
    text: String,
}

/// The fields and the results of a search in one document.
pub struct FindBar {
    tab: Entity<Tab>,
    input: Entity<InputState>,
    /// The new text for the results.
    replacement: Entity<InputState>,
    shows_replacement: bool,
    replaced: Option<Replaced>,
    query: SearchQuery,
    /// Explains why the pattern is not valid.
    error: Option<SharedString>,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<Closed> for FindBar {}

impl FindBar {
    /// Starts a search with the options and the text of the search before.
    pub fn new(
        tab: Entity<Tab>,
        query: SearchQuery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in this document"));
        let replacement = cx.new(|cx| InputState::new(window, cx).placeholder("Replace with"));
        let subscriptions = [
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.replaced = None;
                    this.query.text = this.input.read(cx).value().to_string();
                    this.search(true, window, cx);
                }
                InputEvent::PressEnter { shift, .. } => {
                    this.step(if *shift { -1 } else { 1 }, window, cx);
                }
                InputEvent::Focus | InputEvent::Blur => {}
            }),
            cx.subscribe_in(
                &replacement,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::Change => {
                        this.replaced = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.replace_current(window, cx),
                    InputEvent::Focus | InputEvent::Blur => {}
                },
            ),
            cx.subscribe_in(&tab, window, |this, tab, event, window, cx| {
                if *event == TabEvent::Changed {
                    let text = tab.read(cx).editor().read(cx).document().text();
                    this.replaced.take_if(|replaced| replaced.text != text);
                    this.search(false, window, cx);
                }
            }),
            cx.on_release(|this, cx| {
                this.tab
                    .update(cx, |tab, cx| tab.set_search(Vec::new(), 0, cx));
            }),
        ];
        let mut bar = Self {
            tab,
            input,
            replacement,
            shows_replacement: false,
            replaced: None,
            query,
            error: None,
            _subscriptions: subscriptions,
        };
        bar.start(window, cx);
        bar
    }

    /// Returns the options for a later search.
    pub fn query(&self) -> &SearchQuery {
        &self.query
    }

    /// Selects the search field. A selected word in the document becomes the query.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tab.read(cx);
        let document = tab.editor().read(cx).document();
        let range = document.selection().range();
        let selection = &document.text()[range.clone()];
        // The search selects its result, which can differ from the query.
        let is_result = tab.search().0.contains(&range);
        if !is_result && !selection.is_empty() && !selection.contains('\n') {
            selection.clone_into(&mut self.query.text);
        }
        let text = self.query.text.clone();
        self.input.update(cx, |input, cx| {
            if *input.value() != *text {
                input.set_value(text, window, cx);
            }
        });
        focus_field(&self.input, 0..self.query.text.len(), window, cx);
        self.search(true, window, cx);
    }

    /// Shows the field for the new text. With `selects`, an open search with a query
    /// moves the keyboard to the field.
    pub fn show_replacement(&mut self, selects: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_replacement = true;
        let field = if selects && !self.query.text.is_empty() {
            &self.replacement
        } else {
            &self.input
        };
        let length = field.read(cx).value().len();
        focus_field(field, 0..length, window, cx);
        cx.notify();
    }

    /// Replaces the current result, and shows the next one after the new text.
    fn replace_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (results, current) = self.tab.read(cx).search();
        if let Some(result) = results.get(current).cloned() {
            let selection = Selection::caret(result.end);
            self.replace(&[result], selection, None, window, cx);
        }
    }

    /// Replaces all results in one step.
    fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tab.read(cx);
        let results = tab.search().0.to_vec();
        // A selected new text would become the query of the next search.
        let selection = tab.editor().read(cx).document().selection();
        let caret = Selection::caret(selection.range().end);
        self.replace(&results, caret, Some(results.len()), window, cx);
    }

    fn replace(
        &mut self,
        results: &[Range<usize>],
        selection: Selection,
        total: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The text of an input method is not complete.
        let fields = [&self.input, &self.replacement];
        if fields.iter().any(|field| field.read(cx).is_composing()) {
            return;
        }
        // An invalid expression has no results.
        let encoding = self.tab.read(cx).format(cx).encoding;
        let Ok(pattern) = Pattern::for_encoding(&self.query, encoding) else {
            return;
        };
        let editor = self.tab.read(cx).editor().clone();
        let text = editor.read(cx).document().text();
        let template = self.replacement.read(cx).value();
        let edit = pattern.replace(text, results, &template, selection);
        editor.update(cx, |editor, cx| {
            editor.edit(Command::Apply(edit), window, cx);
        });
        self.search(total.is_none(), window, cx);
        self.replaced = Some(Replaced {
            total,
            text: editor.read(cx).document().text().to_owned(),
        });
    }

    /// Finds all results. `selects_next` shows the first result after the insertion
    /// point.
    fn search(&mut self, selects_next: bool, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tab.read(cx);
        let document = tab.editor().read(cx).document();
        let results: Vec<Range<usize>> = if self.query.text.is_empty() {
            self.error = None;
            Vec::new()
        } else {
            match Pattern::for_encoding(&self.query, document.format().encoding) {
                Ok(pattern) => {
                    self.error = None;
                    pattern.matches(document.text()).collect()
                }
                Err(error) => {
                    self.error = Some(error.to_string().into());
                    Vec::new()
                }
            }
        };
        // A change of the text can add results before the current one, so the position
        // finds it again. The selection follows its text through every change.
        let (old, current) = tab.search();
        let current = old.get(current).filter(|_| !selects_next);
        let selection = document.selection().range();
        let start = current.unwrap_or(&selection).start;
        let next = results.iter().position(|range| range.start >= start);
        let current = next.unwrap_or_default();
        self.tab
            .update(cx, |tab, cx| tab.set_search(results, current, cx));
        if selects_next {
            self.reveal(window, cx);
        }
        cx.notify();
    }

    fn reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The position of the result takes the place of the number of replacements.
        if let Some(replaced) = &mut self.replaced {
            replaced.total = None;
        }
        let (results, current) = self.tab.read(cx).search();
        if let Some(range) = results.get(current).cloned() {
            let editor = self.tab.read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.reveal(range, window, cx));
        }
    }

    /// Shows another result. The search continues at the other end of the document.
    pub fn step(&mut self, distance: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.tab.update(cx, |tab, cx| {
            let (results, current) = tab.search();
            let count = results.len().cast_signed();
            if count > 0 {
                let next = (current.cast_signed() + distance).rem_euclid(count);
                let results = results.to_vec();
                tab.set_search(results, next.cast_unsigned(), cx);
            }
        });
        self.reveal(window, cx);
        cx.notify();
    }

    fn change_option(
        &mut self,
        change: impl FnOnce(&mut SearchQuery),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        change(&mut self.query);
        self.search(true, window, cx);
    }
}

/// Changes one option of a search.
type Toggle = fn(&mut SearchQuery);

/// Gives a change of an option to the view that searches.
type ChangeOption<V> = fn(&mut V, Toggle, &mut Window, &mut Context<V>);

/// Returns the buttons for the options of a search. The search in the folder has the
/// same options.
pub fn options<V: Render>(
    query: &SearchQuery,
    change: ChangeOption<V>,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let options: [(_, _, _, Toggle); 3] = [
        (
            IconName::CaseSensitive,
            "Match the case",
            query.is_case_sensitive,
            |query| query.is_case_sensitive ^= true,
        ),
        (
            IconName::WholeWord,
            "Match complete words",
            query.matches_whole_words,
            |query| query.matches_whole_words ^= true,
        ),
        (
            IconName::Regex,
            "Use a regular expression",
            query.is_regex,
            |query| query.is_regex ^= true,
        ),
    ];
    h_flex()
        .flex_none()
        .gap_px()
        .children(options.map(|(icon, label, is_on, toggle)| {
            icon_button(label, icon, label)
                .xsmall()
                .selected(is_on)
                .on_click(cx.listener(move |this, _, window, cx| {
                    change(this, toggle, window, cx);
                }))
        }))
}

/// The parts of the search.
impl FindBar {
    /// Returns the position of the current result, the number of replacements, or the
    /// reason why the search has no result.
    fn render_status(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (results, current) = self.tab.read(cx).search();
        let total = self.replaced.as_ref().and_then(|replaced| replaced.total);
        let status: SharedString = if self.error.is_some() {
            "The expression is not valid".into()
        } else if self.query.text.is_empty() {
            SharedString::default()
        } else if let Some(total) = total {
            format!("{} replaced", format::digits(total)).into()
        } else if results.is_empty() {
            "No results".into()
        } else {
            let (current, count) = (format::digits(current + 1), format::digits(results.len()));
            format!("{current} of {count}").into()
        };
        button_caption(status.clone(), cx)
            .id("find-status")
            .test_support()
            .role(Role::Status)
            .aria_label(status)
            .text_size(CAPTION)
            .min_w_0()
            .truncate()
            .when_some(self.error.clone(), |this, error| {
                this.text_color(cx.theme().red).tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(error.clone()).build(window, cx)
                })
            })
    }

    fn render_fields(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let options = options(
            &self.query,
            |this: &mut Self, toggle, window, cx| this.change_option(toggle, window, cx),
            cx,
        );
        let row = || h_flex().h_8();
        v_flex()
            .w(px(FIELD_WIDTH))
            .min_w_0()
            .flex_shrink_1()
            .child(
                row().child(
                    Input::new(&self.input)
                        .small()
                        .aria_label("Find in this document")
                        .suffix(options),
                ),
            )
            .when(self.shows_replacement, |this| {
                this.child(
                    row().child(
                        Input::new(&self.replacement)
                            .small()
                            .aria_label("Replace with"),
                    ),
                )
            })
    }

    fn render_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_empty = self.tab.read(cx).search().0.is_empty();
        let row = || h_flex().h_8().gap_2();
        // In a narrow window, only the fields become narrower.
        v_flex()
            .flex_grow_1()
            .flex_shrink_0()
            .child(
                row()
                    .child(self.render_status(cx))
                    .child(div().flex_1())
                    .child(
                        icon_button("previous", IconName::ChevronUp, "Previous result")
                            .tooltip_with_action(
                                "Previous result",
                                &FindPrevious,
                                Some(WINDOW_CONTEXT),
                            )
                            .disabled(is_empty)
                            .on_click(dispatch(FindPrevious)),
                    )
                    .child(
                        icon_button("next", IconName::ChevronDown, "Next result")
                            .tooltip_with_action("Next result", &FindNext, Some(WINDOW_CONTEXT))
                            .disabled(is_empty)
                            .on_click(dispatch(FindNext)),
                    )
                    .child(
                        icon_button("close-find", IconName::X, "Close the search")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed))),
                    ),
            )
            .when(self.shows_replacement, |this| {
                this.child(
                    row()
                        .child(
                            Button::new("replace")
                                .small()
                                .label("Replace")
                                .disabled(is_empty)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.replace_current(window, cx);
                                })),
                        )
                        .child(
                            Button::new("replace-all")
                                .small()
                                .label("Replace all")
                                .disabled(is_empty)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.replace_all(window, cx);
                                })),
                        ),
                )
            })
    }
}

impl Render for FindBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .id("find")
            .key_context(FIND_CONTEXT)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Closed)))
            .on_action(cx.listener(|_, _: &input::Escape, _, cx| cx.emit(Closed)))
            // After a replacement, the user expects that the command changes the document
            // and not the field.
            .capture_action(cx.listener(|this, _: &input::Undo, window, cx| {
                if this.replaced.is_some() {
                    window.dispatch_action(Box::new(Run(Command::Undo)), cx);
                    cx.stop_propagation();
                }
            }))
            .flex_none()
            .h_10()
            .when(self.shows_replacement, |this| {
                this.h(px(HEIGHT_WITH_REPLACEMENT))
            })
            .px_4()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_fields(cx))
            .child(self.render_buttons(cx))
    }
}

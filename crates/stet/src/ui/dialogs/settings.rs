//! The settings, and the information about the app.

use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
        button::Button,
        dialog::DialogEntrance,
        h_flex,
        input::{Input, InputEvent, InputState},
        radio::{Radio, RadioGroup},
        switch::Switch,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative,
};
use stet_review::{Language, Rule, Term};

use crate::{
    actions::{OpenWebsite, dispatch},
    assets::IconName,
    format,
    model::Kept,
    settings::{LineSpacing, Settings, TEXT_SIZES, TextWidth, Values},
    theme::{BODY, CAPTION, TITLE},
    ui::elements::{caption, choice_focus, icon_button, tab_strip},
};

const WIDTH: f32 = 600.;
const HEIGHT: f32 = 440.;
const ABOUT_WIDTH: f32 = 360.;

/// The version of the app. `script/bundle` passes the version of a published build to
/// the compiler.
const VERSION: &str = match option_env!("STET_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
/// Identifies the build. `script/bundle` passes the value to the compiler.
const BUILD: Option<&str> = option_env!("STET_BUILD");
/// The file that `script/bundle` adds to the app, relative to the executable.
const THIRD_PARTY_LICENSES: &str = "../Resources/ThirdPartyLicenses.txt";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Editor,
    Review,
    Files,
}

struct SettingsView {
    page: Page,
    pages_focus: FocusHandle,
    kept: Entity<Kept>,
    /// The fields for a new term of the glossary.
    avoid: Entity<InputState>,
    prefer: Entity<InputState>,
    _subscriptions: [Subscription; 4],
}

impl SettingsView {
    fn new(kept: Entity<Kept>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let avoid = field("Word to avoid", window, cx);
        let prefer = field("Word to write", window, cx);
        let subscribe =
            |input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>| {
                cx.subscribe_in(input, window, |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.add_term(window, cx),
                    InputEvent::Change => cx.notify(),
                    InputEvent::Focus | InputEvent::Blur => {}
                })
            };
        Self {
            _subscriptions: [
                cx.observe_global::<Settings>(|_, cx| cx.notify()),
                cx.observe(&kept, |_, _, cx| cx.notify()),
                subscribe(&avoid, window, cx),
                subscribe(&prefer, window, cx),
            ],
            page: Page::default(),
            pages_focus: choice_focus(cx),
            kept,
            avoid,
            prefer,
        }
    }

    fn add_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let term = Term {
            avoid: read(&self.avoid),
            prefer: read(&self.prefer),
        };
        if term.avoid.is_empty() {
            return;
        }
        Settings::update(cx, |values| {
            let glossary = &mut values.review.glossary;
            glossary.retain(|known| known.avoid != term.avoid);
            glossary.push(term);
        });
        for input in [&self.prefer, &self.avoid] {
            input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
        }
    }

    fn render_editor(cx: &App) -> Vec<AnyElement> {
        let values = Settings::get(cx);
        let size = values.text_size;
        let is_last = |end: Option<&u8>| end == Some(&size);
        let steps = h_flex()
            .gap_2()
            .child(
                icon_button("smaller", IconName::Minus, "Smaller text")
                    .disabled(is_last(TEXT_SIZES.first()))
                    .on_click(|_, _, cx| {
                        Settings::update(cx, |values| values.change_text_size(false));
                    }),
            )
            .child(
                div()
                    .w_8()
                    .text_center()
                    .text_size(BODY)
                    .child(size.to_string()),
            )
            .child(
                icon_button("larger", IconName::Plus, "Larger text")
                    .disabled(is_last(TEXT_SIZES.last()))
                    .on_click(|_, _, cx| {
                        Settings::update(cx, |values| values.change_text_size(true));
                    }),
            );
        vec![
            row(
                "Text size",
                "The size of the text in a document.",
                steps,
                cx,
            ),
            row(
                "Text width",
                "The number of characters in a line.",
                choice(
                    "text-width",
                    &TextWidth::ALL.map(|width| (width, width.label())),
                    values.text_width,
                    |values, width| values.text_width = width,
                ),
                cx,
            ),
            row(
                "Line spacing",
                "The distance between the lines.",
                choice(
                    "line-spacing",
                    &LineSpacing::ALL.map(|spacing| (spacing, spacing.label())),
                    values.line_spacing,
                    |values, spacing| values.line_spacing = spacing,
                ),
                cx,
            ),
            switch(
                "Save automatically",
                "Stet saves a document one second after your last change.",
                values.saves_automatically,
                |values, is_on| values.saves_automatically = is_on,
                cx,
            ),
        ]
    }

    fn render_files(cx: &App) -> Vec<AnyElement> {
        let values = Settings::get(cx);
        vec![
            switch(
                "Open the last folder at the start",
                "Stet also opens the documents of the last session.",
                values.reopens_folder,
                |values, is_on| values.reopens_folder = is_on,
                cx,
            ),
            row(
                "Line breaks of new documents",
                "Stet keeps the line breaks of an existing file.",
                choice(
                    "line-breaks",
                    &[(false, "LF"), (true, "CRLF")],
                    values.uses_crlf,
                    |values, uses_crlf| values.uses_crlf = uses_crlf,
                ),
                cx,
            ),
        ]
    }

    fn render_review(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let values = Settings::get(cx).clone();
        let mut rows = vec![
            section("Languages", cx),
            switch(
                "English",
                "Reviews the paragraphs in English.",
                values.reviews_english,
                |values, is_on| values.reviews_english = is_on,
                cx,
            ),
            switch(
                "Japanese",
                "Reviews the paragraphs in Japanese.",
                values.reviews_japanese,
                |values, is_on| values.reviews_japanese = is_on,
                cx,
            ),
            section("Rules", cx),
        ];
        // The two rules have their own sections.
        let rules = Rule::ALL
            .into_iter()
            .filter(|rule| !matches!(rule, Rule::Glossary | Rule::Spelling));
        rows.extend(rules.map(|rule| {
            let language = match rule.languages() {
                [Language::English] => " English only.",
                [Language::Japanese] => " Japanese only.",
                _ => "",
            };
            switch(
                rule.title(),
                format!("{}{language}", rule.summary()),
                !values.review.disabled.contains(&rule),
                move |values, is_on| {
                    let disabled = &mut values.review.disabled;
                    if is_on {
                        disabled.remove(&rule);
                    } else {
                        disabled.insert(rule);
                    }
                },
                cx,
            )
        }));
        rows.push(section("Spelling", cx));
        rows.push(switch(
            "Check the spelling",
            "Stet asks the spelling checker of macOS, and marks the unknown words. It skips \
             names, code, and Japanese.",
            values.checks_spelling,
            |values, is_on| values.checks_spelling = is_on,
            cx,
        ));
        rows.push(section("Glossary", cx));
        rows.push(self.render_glossary(&values.review.glossary, cx));
        rows.push(section("Kept places", cx));
        let count = self.kept.read(cx).count();
        let kept = self.kept.clone();
        rows.push(row(
            format::count(count, "place"),
            "Stet does not mark the places that you decided to keep.",
            Button::new("clear-kept")
                .outline()
                .small()
                .label("Review all again")
                .disabled(count == 0)
                .on_click(move |_, _, cx| {
                    kept.update(cx, |kept, cx| {
                        kept.clear();
                        cx.notify();
                    });
                }),
            cx,
        ));
        rows
    }

    fn render_glossary(&self, terms: &[Term], cx: &mut Context<Self>) -> AnyElement {
        let is_empty = self.avoid.read(cx).value().trim().is_empty();
        let theme = cx.theme();
        let list = terms.iter().enumerate().map(|(index, term)| {
            let avoid = term.avoid.clone();
            h_flex()
                .h_8()
                .gap_2()
                .text_size(BODY)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(term.avoid.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(term.prefer.is_empty(), |this| {
                            this.text_color(theme.muted_foreground)
                        })
                        .child(if term.prefer.is_empty() {
                            "No replacement".to_owned()
                        } else {
                            term.prefer.clone()
                        }),
                )
                .child(
                    icon_button(("remove-term", index), IconName::Trash, "Remove the term")
                        .on_click(move |_, _, cx| {
                            Settings::update(cx, |values| {
                                values.review.glossary.retain(|term| term.avoid != avoid);
                            });
                        }),
                )
        });
        let list: Vec<_> = list.collect();
        v_flex()
            .gap_1()
            .pb_2()
            .child(caption(
                "Stet marks the words on the left, and suggests the words on the right.",
                cx,
            ))
            .children(list)
            .child(
                h_flex()
                    .gap_2()
                    .pt_1()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.avoid).small().aria_label("Word to avoid")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.prefer).small().aria_label("Word to write")),
                    )
                    .child(
                        Button::new("add-term")
                            .outline()
                            .small()
                            .label("Add")
                            .disabled(is_empty)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_term(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = match self.page {
            Page::Editor => Self::render_editor(cx),
            Page::Review => self.render_review(cx),
            Page::Files => Self::render_files(cx),
        };
        let view = cx.entity();
        let strip = tab_strip(
            "Pages of the settings",
            &[
                (Page::Editor, "Editor"),
                (Page::Review, "Review"),
                (Page::Files, "Files"),
            ],
            self.page,
            &self.pages_focus,
            move |page, _, cx| {
                view.update(cx, |this, cx| {
                    this.page = page;
                    cx.notify();
                });
            },
            window,
            cx,
        );
        v_flex()
            .h(px(HEIGHT))
            .gap_2()
            .child(div().ml_neg_2().child(strip))
            .child(
                v_flex()
                    // A new page starts at its first row.
                    .id(("settings", self.page as usize))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pr_3()
                    .children(rows),
            )
    }
}

fn section(title: &'static str, cx: &App) -> AnyElement {
    div()
        .pt_4()
        .pb_1()
        .text_size(CAPTION)
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(title)
        .into_any_element()
}

/// Shows a setting with its explanation on the left and its control on the right.
fn row(
    title: impl Into<SharedString>,
    explanation: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    h_flex()
        .flex_none()
        .py_2()
        .gap_4()
        .justify_between()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_size(BODY).font_medium().child(title.into()))
                .child(caption(explanation, cx).line_height(relative(1.4))),
        )
        .child(div().flex_none().child(control))
        .into_any_element()
}

fn switch(
    title: &'static str,
    explanation: impl Into<SharedString>,
    is_on: bool,
    change: impl Fn(&mut Values, bool) + 'static,
    cx: &App,
) -> AnyElement {
    let control = Switch::new(title)
        .checked(is_on)
        .accessibility_label(title)
        .on_change(move |is_on, _, cx| {
            Settings::update(cx, |values| change(values, *is_on));
        });
    row(title, explanation, control, cx)
}

fn choice<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(T, &'static str)],
    selected: T,
    change: fn(&mut Values, T),
) -> impl IntoElement + use<T> {
    let values: Vec<T> = options.iter().map(|(value, _)| *value).collect();
    let position = values.iter().position(|value| *value == selected);
    RadioGroup::horizontal(id)
        .gap_3()
        .children(
            options
                .iter()
                .map(|(_, label)| Radio::new(*label).label(*label)),
        )
        .selected_index(position)
        .on_change(move |index, _, cx| {
            if let Some(value) = values.get(*index) {
                Settings::update(cx, |settings| change(settings, *value));
            }
        })
}

/// Shows the settings.
pub fn open(kept: Entity<Kept>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| SettingsView::new(kept, window, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title("Settings")
            .w(px(WIDTH))
            .entrance(DialogEntrance::FadeSlide)
            .child(view.clone())
    });
}

fn version() -> String {
    match BUILD {
        Some(build) => format!("Stet {VERSION} ({build})"),
        None => format!("Stet {VERSION}"),
    }
}

/// Returns the file with the licenses of the libraries. An executable outside a bundle
/// has no such file.
fn third_party_licenses() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let file = executable.parent()?.join(THIRD_PARTY_LICENSES);
    file.is_file().then_some(file)
}

/// Shows the version of the app.
pub fn about(window: &mut Window, cx: &mut App) {
    let licenses = third_party_licenses();
    window.open_dialog(cx, move |dialog, _, cx| {
        let licenses = licenses.clone();
        dialog
            .title("About Stet")
            .w(px(ABOUT_WIDTH))
            .entrance(DialogEntrance::FadeSlide)
            .child(
                v_flex()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().text_size(TITLE).font_semibold().child(version()))
                            .child(caption("Free software under the MIT License", cx)),
                    )
                    .child(
                        div()
                            .text_size(BODY)
                            .line_height(relative(1.5))
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                "Editors write “stet” in a margin to keep a text as it is. \
                                 Stet reviews your documents on this Mac, and sends nothing.",
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("website")
                                    .outline()
                                    .small()
                                    .label("Stet on GitHub")
                                    .on_click(dispatch(OpenWebsite)),
                            )
                            .children(licenses.map(|file| {
                                Button::new("third-party-licenses")
                                    .outline()
                                    .small()
                                    .label("Licenses of the libraries")
                                    .on_click(move |_, _, cx| cx.open_with_system(&file))
                            })),
                    ),
            )
    });
}

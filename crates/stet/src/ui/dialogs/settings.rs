//! The settings, and the information about the app.

use std::{path::PathBuf, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Axis, Context, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Text, Window,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
        button::Button,
        dialog::DialogEntrance,
        h_flex,
        input::{Input, InputEvent, InputState},
        label::Label,
        radio::{Radio, RadioGroup},
        setting::{
            RenderOptions, SettingGroup, SettingItem, SettingPage, Settings as Pages, SettingsState,
        },
        switch::Switch,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative, text,
};
use stet_review::{Language, Rule, Term};

use crate::{
    actions::{OpenWebsite, dispatch},
    assets::IconName,
    format,
    model::Kept,
    settings::{LineSpacing, Settings, TEXT_SIZES, TextWidth, Values},
    theme::{BODY, TITLE},
    ui::elements::{caption, icon_button},
};

const WIDTH: f32 = 800.;
const HEIGHT: f32 = 480.;
/// The height of the title, the margins of the dialog, and the margins of the window.
const HEIGHT_AROUND_PAGES: f32 = 112.;
/// The width of the list with the pages.
const PAGE_LIST_WIDTH: f32 = 180.;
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

/// The pages of the settings, and the fields that keep their text between two drawings.
struct SettingsView {
    pages: Entity<SettingsState>,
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
            pages: cx.new(|cx| SettingsState::new(window, cx)),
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

    fn review_page(&self, cx: &Context<Self>) -> SettingPage {
        let languages = SettingGroup::new()
            .title("Languages")
            .item(switch(
                "English",
                "Reviews the paragraphs in English.",
                |values| values.reviews_english,
                |values, is_on| values.reviews_english = is_on,
            ))
            .item(switch(
                "Japanese",
                "Reviews the paragraphs in Japanese.",
                |values| values.reviews_japanese,
                |values, is_on| values.reviews_japanese = is_on,
            ));
        // The two rules have their own groups.
        let rules = Rule::ALL
            .into_iter()
            .filter(|rule| !matches!(rule, Rule::Glossary | Rule::Spelling));
        let spelling = SettingGroup::new().title("Spelling").item(switch(
            "Check the spelling",
            "Stet asks the spelling checker of macOS, and marks the unknown words. It skips \
             names, code, and Japanese.",
            |values| values.checks_spelling,
            |values, is_on| values.checks_spelling = is_on,
        ));
        page("Review", IconName::SpellCheck)
            .group(languages)
            .group(SettingGroup::new().title("Rules").items(rules.map(rule)))
            .group(spelling)
            .group(self.glossary_group(cx))
            .group(self.kept_group(cx))
    }

    fn glossary_group(&self, cx: &Context<Self>) -> SettingGroup {
        let terms = SettingItem::render(|_, _, cx| terms(&Settings::get(cx).review.glossary, cx));
        let view = cx.weak_entity();
        let (avoid, prefer) = (self.avoid.clone(), self.prefer.clone());
        let field = |input: &Entity<InputState>, label: &'static str| {
            let input = Input::new(input).small().aria_label(label);
            div().flex_1().min_w_0().child(input)
        };
        let new_term = SettingItem::render(move |_, _, cx| {
            let is_empty = avoid.read(cx).value().trim().is_empty();
            let view = view.clone();
            h_flex()
                .gap_2()
                .child(field(&avoid, "Word to avoid"))
                .child(field(&prefer, "Word to write"))
                .child(
                    Button::new("add-term")
                        .outline()
                        .small()
                        .label("Add")
                        .disabled(is_empty)
                        .on_click(move |_, window, cx| {
                            // The dialog can be closed.
                            let _ = view.update(cx, |this, cx| this.add_term(window, cx));
                        }),
                )
        });
        let keywords = ["glossary", "words", "terms"];
        let has_terms = !Settings::get(cx).review.glossary.is_empty();
        SettingGroup::new()
            .title("Glossary")
            .description("Stet marks the words on the left, and suggests the words on the right.")
            .items(has_terms.then(|| terms.keywords(keywords)))
            .item(new_term.keywords(keywords))
    }

    fn kept_group(&self, cx: &Context<Self>) -> SettingGroup {
        let kept = self.kept.clone();
        let count = kept.read(cx).count();
        let clear = move |_: &RenderOptions, _: &App| {
            let kept = kept.clone();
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
                })
        };
        SettingGroup::new().title("Kept places").item(setting(
            format::count(count, "place"),
            "Stet does not mark the places that you decided to keep.",
            clear,
        ))
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let space = window.viewport_size().height - px(HEIGHT_AROUND_PAGES);
        let theme = cx.theme();
        div()
            .h(px(HEIGHT).min(space))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(
                Pages::new("settings")
                    .state(&self.pages)
                    .sidebar_width(px(PAGE_LIST_WIDTH))
                    .page(editor_page())
                    .page(self.review_page(cx))
                    .page(files_page()),
            )
    }
}

fn editor_page() -> SettingPage {
    let text = SettingGroup::new()
        .title("Text")
        .item(setting(
            "Text size",
            "The size of the text in a document.",
            |_, cx| text_size(cx),
        ))
        .item(choice(
            "Text width",
            "The number of characters in a line.",
            &TextWidth::ALL.map(|width| (width, width.label())),
            |values| values.text_width,
            |values, width| values.text_width = width,
        ))
        .item(choice(
            "Line spacing",
            "The distance between the lines.",
            &LineSpacing::ALL.map(|spacing| (spacing, spacing.label())),
            |values| values.line_spacing,
            |values, spacing| values.line_spacing = spacing,
        ));
    page("Editor", IconName::FileText)
        .group(text)
        .group(SettingGroup::new().title("Save").item(switch(
            "Save automatically",
            "Stet saves a document one second after your last change.",
            |values| values.saves_automatically,
            |values, is_on| values.saves_automatically = is_on,
        )))
}

fn files_page() -> SettingPage {
    page("Files", IconName::Folder).group(
        SettingGroup::new()
            .item(switch(
                "Open the last folder at the start",
                "Stet also opens the documents of the last session.",
                |values| values.reopens_folder,
                |values, is_on| values.reopens_folder = is_on,
            ))
            .item(choice(
                "Line breaks of new documents",
                "Stet keeps the line breaks of an existing file.",
                &[(false, "LF"), (true, "CRLF")],
                |values| values.uses_crlf,
                |values, uses_crlf| values.uses_crlf = uses_crlf,
            )),
    )
}

/// Returns a page without the button that resets its settings.
fn page(title: &'static str, icon: IconName) -> SettingPage {
    SettingPage::new(title)
        .icon(Icon::new(icon))
        .resettable(false)
}

/// Returns the buttons that change the text size by one step.
fn text_size(cx: &App) -> impl IntoElement + use<> {
    let size = Settings::get(cx).text_size;
    let is_last = |end: Option<&u8>| end == Some(&size);
    h_flex()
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
                .child(text!(size.to_string())),
        )
        .child(
            icon_button("larger", IconName::Plus, "Larger text")
                .disabled(is_last(TEXT_SIZES.last()))
                .on_click(|_, _, cx| {
                    Settings::update(cx, |values| values.change_text_size(true));
                }),
        )
}

/// Returns the switch of a rule for the review.
fn rule(rule: Rule) -> SettingItem {
    let language = match rule.languages() {
        [Language::English] => " English only.",
        [Language::Japanese] => " Japanese only.",
        _ => "",
    };
    switch(
        rule.title(),
        format!("{}{language}", rule.summary()),
        move |values| !values.review.disabled.contains(&rule),
        move |values, is_on| {
            let disabled = &mut values.review.disabled;
            if is_on {
                disabled.remove(&rule);
            } else {
                disabled.insert(rule);
            }
        },
    )
}

/// Shows the terms of the glossary with their replacements.
fn terms(terms: &[Term], cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let word = |text: Text| div().flex_1().min_w_0().truncate().child(text);
    let list = terms.iter().enumerate().map(|(index, term)| {
        let avoid = term.avoid.clone();
        let replacement = if term.prefer.is_empty() {
            word(text!("No replacement")).text_color(muted)
        } else {
            word(text!(term.prefer.clone()))
        };
        h_flex()
            .id(("term", index))
            .h_8()
            .gap_2()
            .text_size(BODY)
            .child(word(text!(term.avoid.clone())))
            .child(replacement)
            .child(
                icon_button(
                    ("remove-term", index),
                    IconName::Trash,
                    format!("Remove {avoid}"),
                )
                .on_click(move |_, _, cx| {
                    Settings::update(cx, |values| {
                        values.review.glossary.retain(|term| term.avoid != avoid);
                    });
                }),
            )
    });
    let list: Vec<_> = list.collect();
    v_flex().children(list)
}

/// Returns a setting with a control on the right, or below the texts in a narrow dialog.
///
/// VoiceOver does not read the description of [`SettingItem::new`]. The function shows the
/// same layout with a node for each text.
fn setting<E: IntoElement>(
    title: impl Into<SharedString>,
    explanation: impl Into<SharedString>,
    control: impl Fn(&RenderOptions, &App) -> E + 'static,
) -> SettingItem {
    let (title, explanation) = (title.into(), explanation.into());
    let words = [title.clone(), explanation.clone()];
    SettingItem::render(move |options, _, cx| {
        let is_narrow = options.layout() == Axis::Vertical;
        let texts = v_flex()
            .map(|this| {
                if is_narrow {
                    this.w_full()
                } else {
                    this.flex_1().max_w_3_5()
                }
            })
            .child(Label::new(title.clone()).text_sm())
            .child(
                div()
                    .size_full()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(text!(explanation.clone())),
            );
        div()
            .w_full()
            .map(|this| {
                if is_narrow {
                    this.v_flex()
                } else {
                    this.h_flex().justify_between()
                }
            })
            .gap_3()
            .child(texts)
            .child(div().id("field").child(control(options, cx)))
    })
    // The search of the settings compares the words.
    .keywords(words)
}

/// Returns a setting that is on or off. The test and VoiceOver find the switch by `title`.
fn switch(
    title: &'static str,
    explanation: impl Into<SharedString>,
    get: impl Fn(&Values) -> bool + 'static,
    set: impl Fn(&mut Values, bool) + 'static,
) -> SettingItem {
    let set = Rc::new(set);
    setting(title, explanation, move |options, cx| {
        let set = set.clone();
        Switch::new("check")
            .accessibility_label(title)
            .checked(get(Settings::get(cx)))
            .with_size(options.size())
            .on_click(move |is_on, _, cx| Settings::update(cx, |values| set(values, *is_on)))
    })
    .id(title)
}

/// Returns a setting with a fixed list of values.
fn choice<T: Copy + PartialEq + 'static>(
    title: &'static str,
    explanation: &'static str,
    options: &[(T, &'static str)],
    get: fn(&Values) -> T,
    set: fn(&mut Values, T),
) -> SettingItem {
    let options = options.to_vec();
    let control = move |_: &RenderOptions, cx: &App| {
        let selected = get(Settings::get(cx));
        let values: Vec<T> = options.iter().map(|(value, _)| *value).collect();
        let position = values.iter().position(|value| *value == selected);
        let choices = options
            .iter()
            .map(|(_, label)| Radio::new(*label).label(*label));
        RadioGroup::horizontal(title)
            .gap_3()
            .children(choices)
            .selected_index(position)
            .on_change(move |index, _, cx| {
                if let Some(value) = values.get(*index) {
                    Settings::update(cx, |settings| set(settings, *value));
                }
            })
    };
    setting(title, explanation, control).id(title)
}

/// Shows the settings.
pub fn open(kept: Entity<Kept>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| SettingsView::new(kept, window, cx));
    let pages = view.read(cx).pages.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title("Settings")
            .w(px(WIDTH))
            .entrance(DialogEntrance::FadeSlide)
            // The Return key adds a term. It must not close the dialog.
            .on_ok(|_, _, _| false)
            .child(view.clone())
    });
    // The dialog takes the focus when it appears for the first time.
    window.defer(cx, move |window, cx| {
        pages.focus_handle(cx).focus(window, cx);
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
                            .child(
                                div()
                                    .text_size(TITLE)
                                    .font_semibold()
                                    .child(text!(version())),
                            )
                            .child(caption("Free software under the MIT License", cx)),
                    )
                    .child(
                        div()
                            .text_size(BODY)
                            .line_height(relative(1.5))
                            .text_color(cx.theme().muted_foreground)
                            .child(text!(
                                "Editors write “stet” in a margin to keep a text as it is. \
                                 Stet reviews your documents on this Mac, and sends nothing."
                            )),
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

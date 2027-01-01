//! The card in the margin that explains a finding.
//!
//! The `HoverCard` and the `Popover` of GPUI Kit open next to the element that the user
//! points at or clicks. The card also opens with a key, next to a line of the text.

use std::time::Duration;

use gpui_kit::{
    Anchor, Animation, AnimationExt as _, App, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Role, SharedString, Size, StatefulInteractiveElement as _,
    Styled as _, Window, anchored,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    deferred, div,
    prelude::FluentBuilder as _,
    px, relative, text,
};
use stet_editor::MarkPosition;

use super::margin;
use crate::{
    actions::{ApplyFinding, KeepFinding, WINDOW_CONTEXT},
    model::Tab,
    theme::{BODY, CAPTION},
};

const WIDTH: f32 = 288.;
/// The space between the last mark of a line and the card.
const GAP: f32 = 12.;
/// The height of most cards. A line near the lower edge has its card above it.
const USUAL_HEIGHT: f32 = 200.;
/// The space between the card and the edges of the document.
const EDGE: f32 = 12.;
const FADE: Duration = Duration::from_millis(140);

/// Shows a finding next to its line. A narrow margin has no space, so the card then
/// appears below the line.
pub fn render(
    tab: &Entity<Tab>,
    position: &MarkPosition,
    marks: &[margin::Placement],
    index: usize,
    area: Size<Pixels>,
    cx: &App,
) -> impl IntoElement + use<> {
    let mark = marks.iter().find(|mark| mark.index == index);
    let mark_top = mark.map_or(0., |mark| mark.top);
    let line_end = marks
        .iter()
        .filter(|other| (other.top - mark_top).abs() < margin::MARK_SIZE)
        .map(|other| other.left + margin::MARK_SIZE)
        .fold(0., f32::max);
    let beside = px(line_end + GAP);
    let last = (area.width - px(WIDTH + EDGE)).max(px(EDGE));
    // Several marks of one line can be below each other.
    let bottom = (position.top + position.height).max(px(mark_top + margin::MARK_SIZE));
    let (top, anchor) = if beside <= last {
        (position.top, Anchor::TopLeft)
    } else if bottom + px(USUAL_HEIGHT) > area.height && position.top > px(USUAL_HEIGHT) {
        (position.top - px(EDGE / 2.), Anchor::BottomLeft)
    } else {
        (bottom + px(EDGE / 2.), Anchor::TopLeft)
    };
    let card = v_flex()
        .id("card")
        .role(Role::Group)
        .aria_label("Finding")
        .occlude()
        .w(px(WIDTH))
        .p_4()
        .gap_3()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(explanation(tab, index, cx))
        .children(change(tab, index, cx))
        .child(buttons(tab, index, cx))
        .with_animation("card", Animation::new(FADE), |this, progress| {
            this.opacity(progress)
        });
    div()
        .absolute()
        .left(beside.min(last))
        .top(top)
        .child(deferred(
            anchored()
                .anchor(anchor)
                .snap_to_window_with_margin(px(EDGE))
                .child(card),
        ))
}

fn explanation(tab: &Entity<Tab>, index: usize, cx: &App) -> impl IntoElement + use<> {
    let note = &tab.read(cx).notes()[index];
    h_flex()
        .items_start()
        .gap_2()
        .child(margin::mark(note.kind(), margin::color(note.is_kept, cx)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .pt_0p5()
                .child(
                    div()
                        .text_size(BODY)
                        .line_height(relative(1.45))
                        .font_medium()
                        .child(text!(note.finding.reason.clone())),
                )
                .child(
                    div()
                        .text_size(BODY)
                        .line_height(relative(1.45))
                        .text_color(cx.theme().muted_foreground)
                        .child(text!(note.finding.advice.clone())),
                ),
        )
}

/// Shows the text before and after the only replacement, or a list of replacements.
fn change(tab: &Entity<Tab>, index: usize, cx: &App) -> Option<impl IntoElement + use<>> {
    let state = tab.read(cx);
    let note = &state.notes()[index];
    let text = state.editor().read(cx).document().text();
    let theme = cx.theme();
    match note.finding.replacements.as_slice() {
        [] => None,
        [only] => {
            let old = text.get(only.range.clone()).unwrap_or_default();
            Some(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .text_size(BODY)
                    .child(
                        div()
                            .line_through()
                            .text_color(theme.muted_foreground)
                            .child(text!(visible(old))),
                    )
                    .when(!only.text.is_empty(), |this| {
                        this.child(div().font_medium().child(text!(visible(&only.text))))
                    }),
            )
        }
        many => Some(
            h_flex()
                .flex_wrap()
                .gap_2()
                .children(many.iter().enumerate().map(|(position, replacement)| {
                    let tab = tab.clone();
                    let label = if replacement.text.is_empty() {
                        "Delete".into()
                    } else {
                        visible(&replacement.text)
                    };
                    Button::new(("replacement", position))
                        .outline()
                        .small()
                        .label(label)
                        .on_click(move |_, window, cx| {
                            tab.update(cx, |tab, cx| tab.apply_note(index, position, window, cx));
                            focus(&tab, window, cx);
                        })
                })),
        ),
    }
}

/// Returns the text of one line. A space at an end is part of the change, but nobody
/// can see it.
fn visible(text: &str) -> SharedString {
    text.split_whitespace().collect::<Vec<_>>().join(" ").into()
}

fn buttons(tab: &Entity<Tab>, index: usize, cx: &App) -> impl IntoElement + use<> {
    let note = &tab.read(cx).notes()[index];
    let is_kept = note.is_kept;
    let keep = tab.clone();
    let apply = (note.finding.replacements.len() == 1).then(|| {
        let tab = tab.clone();
        Button::new("apply")
            .primary()
            .small()
            .label("Apply")
            .tooltip_with_action("Change the text", &ApplyFinding, Some(WINDOW_CONTEXT))
            .on_click(move |_, window, cx| {
                tab.update(cx, |tab, cx| tab.apply_note(index, 0, window, cx));
                focus(&tab, window, cx);
            })
    });
    let (label, tooltip) = keep_words(is_kept);
    h_flex()
        .gap_2()
        .children(apply)
        .child(
            Button::new("keep")
                .outline()
                .small()
                .label(label)
                .tooltip_with_action(tooltip, &KeepFinding, Some(WINDOW_CONTEXT))
                .on_click(move |_, window, cx| {
                    keep.update(cx, |tab, cx| tab.keep_note(index, !is_kept, cx));
                    focus(&keep, window, cx);
                }),
        )
        .child(div().flex_1())
        .child(
            div()
                .text_size(CAPTION)
                .text_color(cx.theme().muted_foreground)
                .child(text!(note.finding.rule.title())),
        )
}

/// Returns the label and the explanation of the button that keeps a text.
pub fn keep_words(is_kept: bool) -> (&'static str, &'static str) {
    if is_kept {
        ("Review again", "Show the finding again")
    } else {
        ("Stet", "Keep the text as it is")
    }
}

/// Returns to the text, so that the user can continue to write.
fn focus(tab: &Entity<Tab>, window: &mut Window, cx: &mut App) {
    use gpui_kit::Focusable as _;
    let focus = tab.read(cx).editor().focus_handle(cx);
    focus.focus(window, cx);
}

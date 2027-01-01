//! A list whose rows have the same height. The arrow keys move the selected row.
//!
//! The `List` and the `Tree` of GPUI Kit have one selected row. A list of Stet has two: the
//! red mark stays at the open document or finding while the arrow keys move the other row.

use gpui_kit::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, UniformListScrollHandle,
    Window,
    component::{ActiveTheme as _, h_flex, scroll::Scrollbar},
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};

use crate::actions::{Confirm, LIST_CONTEXT, SelectNext, SelectPrevious};

/// The height of a row with one line.
pub const ROW_HEIGHT: f32 = 28.;
/// The height of a row with two lines.
pub const TALL_ROW_HEIGHT: f32 = 48.;

/// The keyboard and the scroll state of a list.
pub struct ListState {
    pub focus: FocusHandle,
    scroll: UniformListScrollHandle,
    pub cursor: Option<usize>,
}

impl ListState {
    pub fn new(cx: &App) -> Self {
        Self {
            // The Tab key moves the keyboard to the list, and the arrow keys to its rows.
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            cursor: None,
        }
    }

    pub fn is_focused_row(&self, index: usize, window: &Window) -> bool {
        self.cursor == Some(index) && self.focus.is_focused(window)
    }

    /// Selects a row, and scrolls to it.
    pub fn select(&mut self, index: usize) {
        self.cursor = Some(index);
        self.show(index);
    }

    /// Scrolls to a row.
    pub fn show(&self, index: usize) {
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }

    fn step(&mut self, distance: isize, len: usize) {
        if let Some(last) = len.checked_sub(1) {
            let next = |cursor: usize| cursor.saturating_add_signed(distance).min(last);
            self.select(self.cursor.map_or(0, next));
        }
    }
}

/// A view with a list.
pub trait Rows: Render + Sized {
    /// The name of the list for VoiceOver.
    const LABEL: &'static str;
    const HEIGHT: f32 = ROW_HEIGHT;

    fn list(&self) -> &ListState;
    fn list_mut(&mut self) -> &mut ListState;
    fn len(&self, cx: &App) -> usize;
    /// Returns whether the row stands for the state of the window.
    fn is_current(&self, _: usize, _: &App) -> bool {
        false
    }
    /// Returns whether the user can select the row.
    fn is_enabled(&self, _: usize) -> bool {
        true
    }
    /// Returns whether the row shows the rows below it. A row without such rows returns
    /// nothing.
    fn is_expanded(&self, _: usize) -> Option<bool> {
        None
    }
    /// Returns the text of a row for VoiceOver.
    fn label(&self, index: usize, cx: &App) -> SharedString;
    /// Returns the text that VoiceOver reads after the label.
    fn description(&self, _: usize, _: &App) -> Option<SharedString> {
        None
    }
    fn render_row(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>);
}

/// Shows the rows of a view.
pub fn render<V: Rows>(
    view: &V,
    id: &'static str,
    window: &Window,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let state = view.list();
    // Without a selected row, the list itself shows that it has the keyboard.
    let has_ring = state.cursor.is_none() && state.focus.is_focused(window);
    let (ring_color, radius) = (cx.theme().ring, cx.theme().radius);
    let rows = uniform_list(
        ElementId::Name(id.into()),
        view.len(cx),
        cx.processor(|this: &mut V, range: std::ops::Range<usize>, window, cx| {
            range
                .map(|index| render_row(this, index, window, cx))
                .collect::<Vec<_>>()
        }),
    )
    .track_scroll(&state.scroll)
    .size_full()
    .pb_2();
    div()
        .id((id, 0_usize))
        .role(Role::List)
        .aria_label(V::LABEL)
        .test_support()
        .key_context(LIST_CONTEXT)
        .track_focus(&state.focus)
        .on_action(cx.listener(|this, _: &SelectNext, _, cx| step(this, 1, cx)))
        .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| step(this, -1, cx)))
        .on_action(cx.listener(|this, _: &Confirm, window, cx| {
            if let Some(index) = this.list().cursor.filter(|index| *index < this.len(cx)) {
                this.activate(index, window, cx);
            }
        }))
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(rows)
        .child(Scrollbar::vertical(&state.scroll))
        .when(has_ring, |this| {
            let ring = div().absolute().inset_0().mx_2().rounded(radius);
            this.child(ring.border_1().border_color(ring_color))
        })
}

fn step<V: Rows>(view: &mut V, distance: isize, cx: &mut Context<V>) {
    let len = view.len(cx);
    view.list_mut().step(distance, len);
    // The next press of the key continues past a title.
    while view
        .list()
        .cursor
        .is_some_and(|index| !view.is_enabled(index) && index > 0 && index + 1 < len)
    {
        view.list_mut().step(distance, len);
    }
    cx.notify();
}

fn render_row<V: Rows>(
    view: &V,
    index: usize,
    window: &mut Window,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let is_current = view.is_current(index, cx);
    let is_focused = view.list().is_focused_row(index, window);
    let is_enabled = view.is_enabled(index);
    let label = view.label(index, cx);
    let description = view.description(index, cx);
    let content = view.render_row(index, window, cx);
    let theme = cx.theme();
    let mark = crate::theme::mark(cx);
    div()
        .id(("row", index))
        .test_support()
        .group("row")
        .role(Role::ListItem)
        .aria_label(label)
        .when_some(description, |this, description| {
            this.aria_description(description)
        })
        .aria_selected(is_current)
        .when_some(view.is_expanded(index), |this, is_expanded| {
            this.aria_expanded(is_expanded)
        })
        .h(px(V::HEIGHT))
        .w_full()
        .px_2()
        .py_px()
        .relative()
        .child(
            h_flex()
                .size_full()
                .min_w_0()
                .rounded(theme.radius)
                .when(is_enabled && !is_current, |this| {
                    this.hover(|this| this.bg(theme.list_hover))
                })
                .when(is_current, |this| this.bg(theme.list_active))
                .when(is_focused, |this| this.border_1().border_color(theme.ring))
                .child(content),
        )
        // The red line marks the selected row, as a line in the margin of a page.
        .when(is_current, |this| {
            this.child(
                div()
                    .absolute()
                    .left_0p5()
                    .top_1p5()
                    .bottom_1p5()
                    .w(px(2.))
                    .rounded_full()
                    .bg(mark),
            )
        })
        .when(is_enabled, |this| {
            this.on_click(cx.listener(move |this, _, window, cx| {
                this.list().focus.focus(window, cx);
                this.list_mut().cursor = Some(index);
                this.activate(index, window, cx);
                cx.notify();
            }))
        })
}

/// Returns a handler for the item of a menu. A menu cannot use the context of its view.
pub fn call<V: Render>(
    view: &Entity<V>,
    run: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
    let view = view.downgrade();
    move |_, window, cx| {
        // The window can be closed.
        let _ = view.update(cx, |view, cx| run(view, window, cx));
    }
}

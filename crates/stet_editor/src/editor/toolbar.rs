//! The commands above a selection.
//!
//! The editor draws the buttons with the colors and the font of its own `Style`. A button of
//! GPUI Kit has the colors of the theme, and an italic or a bold letter needs its own element.

use std::time::Duration;

use gpui_kit::{
    AnyElement, Bounds, BoxShadow, Context, FontWeight, InteractiveElement as _, IntoElement as _,
    MouseButton, ParentElement as _, Pixels, Point, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, Task,
    accesskit::Toggled,
    black, canvas,
    component::{ActiveTheme as _, tooltip::Tooltip},
    div, point, px,
};
use stet_core::{
    editing::InlineFormat,
    markdown::{BlockKind, Style as Format},
};

use super::Editor;
use crate::{
    actions::{Command, EDITOR_CONTEXT, Run},
    icon::Icon,
};

/// The time between the end of the selection and the appearance of the commands.
const DELAY: Duration = Duration::from_millis(300);
/// The space between the commands and the selection.
const DISTANCE: Pixels = px(8.);
/// The side of a button.
const BUTTON: Pixels = px(28.);
/// The side of an icon.
const ICON: Pixels = px(15.);
/// The size of the letters on the buttons.
const LETTER: Pixels = px(14.);
/// The heading levels with a button. The other levels are rare, and they have keys.
const LEVELS: [u8; 3] = [1, 2, 3];

/// The state of the commands above the selection.
#[derive(Default)]
pub(super) struct Toolbar {
    is_visible: bool,
    /// The task that shows the commands.
    task: Option<Task<()>>,
}

/// The sign on a button.
enum Sign {
    Letter(&'static str, fn(gpui_kit::Div) -> gpui_kit::Div),
    Icon(Icon),
}

impl Editor {
    /// Shows the commands above the selection after a short time.
    pub(super) fn show_toolbar_soon(&mut self, cx: &mut Context<Self>) {
        self.toolbar.task = Some(cx.spawn(async move |editor, cx| {
            cx.background_executor().timer(DELAY).await;
            // The editor can be closed now.
            let _: Result<(), _> = editor.update(cx, |editor, cx| {
                editor.toolbar.is_visible = !editor.document.selection().is_empty();
                cx.notify();
            });
        }));
    }

    pub(super) fn hide_toolbar(&mut self) {
        self.toolbar = Toolbar::default();
    }

    /// Returns the commands when they are visible.
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.toolbar.is_visible {
            return None;
        }
        let style = &self.style;
        let mut format = |label, format, sign| {
            let command = Command::Format(format);
            self.button(label, command, sign, self.has_format(format), cx)
        };
        let letter = |div: gpui_kit::Div| div;
        let buttons = [
            format(
                "Bold",
                InlineFormat::Strong,
                Sign::Letter("B", |div| div.font_weight(FontWeight::BOLD)),
            ),
            format(
                "Italic",
                InlineFormat::Emphasis,
                Sign::Letter("I", |div| div.font_weight(FontWeight::MEDIUM).italic()),
            ),
            format("Code", InlineFormat::Code, Sign::Letter("{}", letter)),
            self.button(
                "Link",
                Command::Link,
                Sign::Icon(Icon::Link),
                self.has_style(|style| matches!(style, Format::Link(_))),
                cx,
            ),
        ];
        let level = self.heading_level();
        let headings = LEVELS.map(|button| {
            let is_active = level == Some(button);
            let command = Command::Heading((!is_active).then_some(button));
            let (label, sign) = match button {
                1 => ("Heading 1", "H1"),
                2 => ("Heading 2", "H2"),
                _ => ("Heading 3", "H3"),
            };
            self.button(label, command, Sign::Letter(sign, letter), is_active, cx)
        });
        let shadow = BoxShadow::new(px(0.), px(4.), black().opacity(0.16));
        let toolbar = div()
            .id("commands")
            .occlude()
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(3.))
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(style.border)
            .bg(style.background)
            .shadow(vec![shadow.blur_radius(px(14.))])
            .text_color(style.text)
            .font_family(style.font.clone())
            .text_size(LETTER)
            // A click must not remove the selection.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .children(buttons)
            .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(style.border))
            .children(headings);
        Some(toolbar.into_any_element())
    }

    fn button(
        &self,
        label: &'static str,
        command: Command,
        sign: Sign,
        is_active: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let style = &self.style;
        let color = if is_active { style.link } else { style.text };
        let content = match sign {
            Sign::Letter(letter, format) => format(div()).child(letter).into_any_element(),
            Sign::Icon(icon) => canvas(
                |_, _, _| {},
                move |bounds, (), window, cx| icon.paint(bounds, color, window, cx),
            )
            .size(ICON)
            .into_any_element(),
        };
        let action = Run(command.clone());
        let hover = style.code_background;
        div()
            .id(label)
            .debug_selector(|| label.to_owned())
            .role(gpui_kit::accesskit::Role::Button)
            .aria_label(SharedString::new_static(label))
            .aria_toggled(if is_active {
                Toggled::True
            } else {
                Toggled::False
            })
            .size(BUTTON)
            .flex()
            .items_center()
            .justify_center()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .text_color(color)
            .hover(move |style| style.bg(hover))
            .tooltip(move |window, cx| {
                Tooltip::new(label)
                    .action(&action, Some(EDITOR_CONTEXT))
                    .build(window, cx)
            })
            .on_click(cx.listener(move |editor, _, window, cx| {
                editor.edit(command.clone(), window, cx);
                // The user can add another format to the same text.
                editor.toolbar.is_visible = !editor.document.selection().is_empty();
            }))
            .child(content)
    }

    /// Returns whether the selection is inside a format.
    fn has_format(&self, format: InlineFormat) -> bool {
        self.has_style(|style| match format {
            InlineFormat::Strong => *style == Format::Strong,
            InlineFormat::Emphasis => *style == Format::Emphasis,
            InlineFormat::Strikethrough => *style == Format::Strikethrough,
            InlineFormat::Code => *style == Format::Code,
        })
    }

    fn has_style(&self, matches: impl Fn(&Format) -> bool) -> bool {
        let selection = self.document.selection().range();
        let index = self.markdown.block_at(selection.start);
        let start = self.markdown.range(index).start;
        let block = &self.markdown.blocks()[index];
        let relative = selection.start - start..selection.end - start;
        block.span_around(&relative, matches).is_some()
    }

    fn heading_level(&self) -> Option<u8> {
        let selection = self.document.selection().range();
        let block = &self.markdown.blocks()[self.markdown.block_at(selection.start)];
        match block.kind {
            BlockKind::Heading(level) => Some(level),
            _ => None,
        }
    }

    /// Returns the place of the commands in the window. They are above the first row of
    /// the selection, or below the last row when the space above is too small.
    pub(crate) fn toolbar_origin(&self, toolbar: Size<Pixels>) -> Option<Point<Pixels>> {
        let selection = self.document.selection().range();
        let frame = &self.frame;
        let mut areas = frame.blocks.iter().flat_map(|block| {
            let end = selection.end.saturating_sub(block.start);
            let relative = selection.start.saturating_sub(block.start)..end;
            let areas = if relative.is_empty() {
                Vec::new()
            } else {
                block.layout.areas(&relative, block.scroll)
            };
            let origin = frame.origin(block);
            areas.into_iter().map(move |area| area.bounds + origin)
        });
        let first: Bounds<Pixels> = areas.next()?;
        let last = areas.last().unwrap_or(first);
        let window = frame.bounds;
        if last.bottom() < window.top() || first.top() > window.bottom() {
            return None;
        }
        let above = first.top() - DISTANCE - toolbar.height;
        let below = last.bottom() + DISTANCE;
        let top = if above >= window.top() + DISTANCE {
            above
        } else if below + toolbar.height <= window.bottom() - DISTANCE {
            below
        } else {
            window.top() + DISTANCE
        };
        let left = (first.center().x - toolbar.width / 2.)
            .min(window.right() - DISTANCE - toolbar.width)
            .max(window.left() + DISTANCE);
        Some(point(left.round(), top.round()))
    }
}

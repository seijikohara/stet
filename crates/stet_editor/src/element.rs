//! The element that paints the document.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Corners, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, Focusable as _, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    ImgResourceLoader, InspectorElementId, LayoutId, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Resource, ScrollEvent, Style as LayoutStyle, UnderlineStyle, Window, fill,
    outline, point, px, relative, size,
};

use crate::{
    block::{Area, Shape},
    editor::{Editor, Frame},
    flow::Placed,
    marks::MarkKind,
    style::Style,
};

/// The opacity of the other paragraphs in the focus mode.
const DIMMED: f32 = 0.35;
/// The width of the insertion point.
const CARET_WIDTH: Pixels = px(2.);
/// The distance between the baseline and a line below the text.
const UNDERLINE_DISTANCE: Pixels = px(4.);
/// The diameter of the dots below a text that the user keeps, and their distance.
const DOT: Pixels = px(2.);
const DOT_DISTANCE: Pixels = px(5.);
/// The radius of the corners of a search result.
const RESULT_RADIUS: Pixels = px(3.);
/// The height of the bar that shows the visible part of wide code.
const BAR_HEIGHT: Pixels = px(4.);
/// The space around the bar.
const BAR_INSET: Pixels = px(3.);
/// The smallest width of the bar.
const BAR_WIDTH: Pixels = px(24.);
/// The opacity of the bar.
const BAR_OPACITY: f32 = 0.45;

/// The element that paints an [`Editor`].
pub(crate) struct EditorElement {
    editor: Entity<Editor>,
    /// The commands above the selection.
    toolbar: Option<AnyElement>,
}

impl EditorElement {
    pub(crate) fn new(editor: Entity<Editor>, toolbar: Option<AnyElement>) -> Self {
        Self { editor, toolbar }
    }

    /// Registers the listeners for the mouse.
    fn listen(&self, hitbox: &Hitbox, window: &mut Window) {
        let (editor, area) = (self.editor.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && area.is_hovered(window) && !window.default_prevented() {
                editor.update(cx, |editor, cx| editor.on_mouse_down(event, window, cx));
                window.prevent_default();
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                editor.update(cx, |editor, cx| editor.on_mouse_move(event, window, cx));
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() {
                editor.update(cx, |editor, cx| editor.on_mouse_up(cx));
            }
        });
        let (editor, area) = (self.editor.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase.bubble() && area.should_handle_scroll(window) {
                editor.update(cx, |editor, cx| editor.on_scroll(event, cx));
                cx.stop_propagation();
            }
        });
        let editor = self.editor.clone();
        window.on_modifiers_changed(move |event, window, cx| {
            let position = window.mouse_position();
            editor.update(cx, |editor, cx| {
                editor.update_pointer(position, event.modifiers, cx);
            });
        });
    }
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::View(self.editor.entity_id()))
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = LayoutStyle {
            size: size(relative(1.).into(), relative(1.).into()),
            ..LayoutStyle::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.editor
            .update(cx, |editor, cx| editor.prepare(bounds, window, cx));
        // The window draws the editor again when an image is ready.
        let waiting = self.editor.read(cx).frame().blocks.iter();
        let waiting = waiting
            .flat_map(|block| block.layout.waiting.iter().cloned())
            .collect::<Vec<_>>();
        for file in waiting {
            window.use_asset::<ImgResourceLoader>(&Resource::Path(file), cx);
        }
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.toolbar = self.toolbar.take().and_then(|mut toolbar| {
            let space = AvailableSpace::min_size();
            let size = toolbar.layout_as_root(space, window, cx);
            let origin = self.editor.read(cx).toolbar_origin(size)?;
            toolbar.prepaint_at(origin, window, cx);
            Some(toolbar)
        });
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.editor.focus_handle(cx);
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        self.listen(hitbox, window);
        let cursor: CursorStyle = self.editor.read(cx).cursor_style();
        window.set_cursor_style(cursor, hitbox);
        let painter = Painter::new(self.editor.read(cx));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            painter.paint(window, cx);
            if let Some(toolbar) = &mut self.toolbar {
                toolbar.paint(window, cx);
            }
        });
    }
}

/// The parts of a frame that the element paints.
struct Painter {
    style: Style,
    frame: Frame,
    /// The colors behind the text, and the lines below it, with the ranges in the
    /// document.
    results: Vec<(Range<usize>, Hsla)>,
    underlines: Vec<(Range<usize>, Underline)>,
    selection: Range<usize>,
    caret: Option<Bounds<Pixels>>,
    /// The only block with the usual opacity.
    current: Option<usize>,
    /// The block that shows its horizontal scroll bar.
    wide: Option<usize>,
}

/// The form of a line below the text.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Underline {
    Line { thickness: Pixels, color: Hsla },
    Dots { color: Hsla },
}

impl Painter {
    fn new(editor: &Editor) -> Self {
        let style = editor.style().clone();
        let mut results = Vec::new();
        let mut underlines = Vec::new();
        for (range, kind) in editor.visible_marks() {
            let color = style.mark;
            match kind {
                MarkKind::SearchResult => results.push((range, style.search)),
                MarkKind::CurrentSearchResult => results.push((range, style.current_search)),
                MarkKind::Suggestion => {
                    let thickness = px(1.);
                    underlines.push((range, Underline::Line { thickness, color }));
                }
                MarkKind::Warning => {
                    let thickness = px(2.);
                    underlines.push((range, Underline::Line { thickness, color }));
                }
                MarkKind::Kept => underlines.push((range, Underline::Dots { color })),
            }
        }
        let mut selection = editor.document().selection().range();
        if let Some(marked) = editor.document().marked() {
            // The input method shows its text with a line. A thick line is below the part
            // that the next key changes.
            let color = style.text;
            let line = |thickness| Underline::Line { thickness, color };
            underlines.push((marked, line(px(1.))));
            underlines.push((std::mem::take(&mut selection), line(px(2.))));
        }
        Self {
            caret: editor.visible_caret(),
            current: editor.current_block(),
            wide: editor.wide_block(),
            frame: editor.frame().clone(),
            style,
            results,
            underlines,
            selection,
        }
    }

    fn paint(&self, window: &mut Window, cx: &mut App) {
        for block in &self.frame.blocks {
            if block.top < self.frame.bounds.size.height && block.bottom() > px(0.) {
                window.paint_layer(|window| self.paint_block(block, window, cx));
            }
        }
        if let Some(caret) = self.caret {
            let origin = self.frame.bounds.origin + caret.origin - point(CARET_WIDTH / 2., px(0.));
            let bounds = Bounds::new(origin, size(CARET_WIDTH, caret.size.height));
            window.paint_layer(|window| {
                window.paint_quad(fill(bounds, self.style.caret).corner_radii(CARET_WIDTH / 2.));
            });
        }
    }

    fn paint_block(&self, block: &Placed, window: &mut Window, cx: &mut App) {
        let origin = self.frame.origin(block);
        let is_dimmed = self.current.is_some_and(|current| current != block.index);
        let opacity = if is_dimmed { DIMMED } else { 1. };
        let layout = &block.layout;
        for shape in &layout.shapes {
            paint_shape(shape, origin, opacity, self.style.background, window, cx);
        }
        let clip = layout.wide.map(|wide| ContentMask {
            bounds: wide.bounds + origin,
        });
        let clip = |is_wide: bool| clip.filter(|_| is_wide);
        window.with_content_mask(clip(true), |window| {
            for (bounds, color) in &layout.lines {
                let bounds = *bounds + origin - point(block.scroll, px(0.));
                window.paint_quad(fill(bounds, color.opacity(opacity)));
            }
        });
        for text in &layout.boxes {
            window.with_content_mask(clip(text.is_wide), |window| {
                for (bounds, color) in text.paragraph.backgrounds() {
                    let bounds = bounds + origin + text.origin(block.scroll);
                    let color = color.opacity(opacity);
                    window.paint_quad(fill(bounds, color).corner_radii(RESULT_RADIUS));
                }
            });
        }
        for (range, color) in &self.results {
            for area in self.areas(block, range) {
                window.with_content_mask(clip(area.is_wide), |window| {
                    let bounds = area.around_letters() + origin;
                    window.paint_quad(fill(bounds, *color).corner_radii(RESULT_RADIUS));
                });
            }
        }
        for area in self.areas(block, &self.selection) {
            window.with_content_mask(clip(area.is_wide), |window| {
                window.paint_quad(fill(area.bounds + origin, self.style.selection));
            });
        }
        for (place, label) in &layout.labels {
            label.paint(origin + *place, opacity, window);
        }
        for text in &layout.boxes {
            window.with_content_mask(clip(text.is_wide), |window| {
                let origin = origin + text.origin(block.scroll);
                text.paragraph.paint(origin, opacity, window);
            });
        }
        for (range, underline) in &self.underlines {
            for area in self.areas(block, range) {
                window.with_content_mask(clip(area.is_wide), |window| {
                    paint_underline(*underline, &area, origin, opacity, window);
                });
            }
        }
        if self.wide == Some(block.index) {
            self.paint_bar(block, window);
        }
    }

    /// Returns the areas of a range of the document in a block.
    fn areas(&self, block: &Placed, range: &Range<usize>) -> Vec<Area> {
        if range.is_empty() || range.end <= block.start {
            return Vec::new();
        }
        let relative = range.start.saturating_sub(block.start)..range.end - block.start;
        block.layout.areas(&relative, block.scroll)
    }

    /// Paints a bar below the part of a block that the user can scroll to the side.
    fn paint_bar(&self, block: &Placed, window: &mut Window) {
        let Some(wide) = block.layout.wide else {
            return;
        };
        let track = wide.bounds.size.width - BAR_INSET * 2.;
        let width = (track * (wide.bounds.size.width / wide.content)).max(BAR_WIDTH);
        let shift = (track - width) * (block.scroll / wide.limit().max(px(1.)));
        let corner = point(
            wide.bounds.left() + BAR_INSET + shift,
            wide.bounds.bottom() - BAR_HEIGHT - BAR_INSET,
        );
        let bounds = Bounds::new(self.frame.origin(block) + corner, size(width, BAR_HEIGHT));
        let color = self.style.muted.opacity(BAR_OPACITY);
        window.paint_quad(fill(bounds, color).corner_radii(BAR_HEIGHT / 2.));
    }
}

fn paint_shape(
    shape: &Shape,
    origin: Point<Pixels>,
    opacity: f32,
    background: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    match shape {
        Shape::Fill {
            bounds,
            color,
            radius,
        } => {
            let quad = fill(*bounds + origin, color.opacity(opacity));
            window.paint_quad(quad.corner_radii(*radius));
        }
        Shape::Outline {
            bounds,
            color,
            radius,
        } => {
            let quad = outline(
                *bounds + origin,
                color.opacity(opacity),
                gpui_kit::BorderStyle::Solid,
            );
            window.paint_quad(quad.corner_radii(*radius));
        }
        Shape::Icon {
            bounds,
            icon,
            color,
        } => icon.paint(*bounds + origin, color.opacity(opacity), window, cx),
        Shape::Picture { bounds, picture } => {
            let bounds = *bounds + origin;
            let image = picture.image.clone();
            let radii = Corners::default();
            let result = window.paint_image(bounds, bounds, radii, image, 0, false);
            if let Err(error) = result {
                log::warn!("cannot paint an image: {error}");
            }
            if opacity < 1. {
                // GPUI has no opacity for images. The color of the window dims them.
                let cover = background.opacity(1. - opacity);
                window.paint_layer(|window| window.paint_quad(fill(bounds, cover)));
            }
        }
    }
}

fn paint_underline(
    underline: Underline,
    area: &Area,
    origin: Point<Pixels>,
    opacity: f32,
    window: &mut Window,
) {
    let left = area.bounds.left();
    let top = area.bounds.top() + area.baseline + UNDERLINE_DISTANCE;
    let start = origin + point(left, top);
    let width = area.text_width;
    match underline {
        Underline::Line { thickness, color } => {
            let style = UnderlineStyle {
                thickness,
                color: Some(color.opacity(opacity)),
                wavy: false,
            };
            window.paint_underline(start, width, &style);
        }
        Underline::Dots { color } => {
            let mut x = px(0.);
            while x + DOT <= width {
                let bounds = Bounds::new(start + point(x, px(0.)), size(DOT, DOT));
                let quad = fill(bounds, color.opacity(opacity));
                window.paint_quad(quad.corner_radii(DOT / 2.));
                x += DOT_DISTANCE;
            }
        }
    }
}

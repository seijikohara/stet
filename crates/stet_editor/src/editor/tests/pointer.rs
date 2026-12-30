//! Tests of the mouse.

use std::time::Duration;

use gpui_kit::{
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent,
    TestAppContext,
};

use super::*;

/// The time after which the commands above the selection are visible.
const TOOLBAR_DELAY: Duration = Duration::from_millis(400);

impl Fixture<'_> {
    fn press_button(&mut self, position: Point<Pixels>, click_count: usize, modifiers: Modifiers) {
        self.cx.simulate_event(MouseDownEvent {
            position,
            modifiers,
            click_count,
            ..MouseDownEvent::default()
        });
    }

    fn release_button(&mut self, position: Point<Pixels>) {
        self.cx.simulate_event(MouseUpEvent {
            position,
            ..MouseUpEvent::default()
        });
    }

    fn click(&mut self, position: Point<Pixels>, count: usize, modifiers: Modifiers) {
        for click_count in 1..=count {
            self.press_button(position, click_count, modifiers);
            self.release_button(position);
        }
    }

    fn drag(&mut self, position: Point<Pixels>) {
        self.cx.simulate_event(MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            ..MouseMoveEvent::default()
        });
    }
}

#[gpui_kit::test]
fn a_click_moves_the_insertion_point(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("# Title\n\nOne two three.\nFour **five** six.\n\n", cx);
    let place = fixture.place_of("wo three");
    fixture.click(place, 1, Modifiers::default());
    assert!(fixture.text().contains("One t¦wo three"));
    fixture.click(place, 2, Modifiers::default());
    assert!(fixture.text().contains("One ¦two¦ three"));
    fixture.click(place, 3, Modifiers::default());
    assert!(fixture.text().contains("\n¦One two three.¦\nFour"));
    // The Shift key extends the selection from its start.
    let place = fixture.place_of("six");
    fixture.click(place, 1, Modifiers::shift());
    assert!(
        fixture
            .text()
            .contains("\n¦One two three.\nFour **five** ¦six")
    );
    // Below the text, the click goes to the end of the document.
    let place = point(px(300.), HEIGHT - px(10.));
    fixture.click(place, 1, Modifiers::default());
    assert!(fixture.text().ends_with("six.\n\n¦"));
}

#[gpui_kit::test]
fn a_drag_selects_text_and_scrolls(cx: &mut TestAppContext) {
    let text = "One two three four.\n\n".repeat(60);
    let mut fixture = Fixture::new(&text, cx);
    let (start, end) = (fixture.place_of("two"), fixture.place_of("our"));
    fixture.press_button(start, 1, Modifiers::default());
    fixture.drag(end);
    assert!(fixture.text().starts_with("One ¦two three f¦our"));
    // The words stay complete during a drag after a double click.
    fixture.release_button(end);
    fixture.press_button(start, 1, Modifiers::default());
    fixture.release_button(start);
    fixture.press_button(start, 2, Modifiers::default());
    fixture.drag(end);
    assert!(fixture.text().starts_with("One ¦two three four¦."));
    // Below the window, the editor scrolls until the user releases the button.
    let outside = point(end.x, HEIGHT + px(60.));
    fixture.drag(outside);
    let before = fixture.read(Editor::scroll_position);
    fixture.cx.executor().advance_clock(Duration::from_secs(1));
    fixture.cx.run_until_parked();
    let after = fixture.read(Editor::scroll_position);
    assert!(after.block > before.block, "{before:?} {after:?}");
    let selected = fixture.head();
    fixture.release_button(outside);
    fixture.cx.executor().advance_clock(Duration::from_secs(1));
    fixture.cx.run_until_parked();
    let end = fixture.read(Editor::scroll_position);
    assert_eq!(end.block, after.block);
    assert!((end.offset - after.offset).abs() < px(0.1), "{end:?}");
    assert_eq!(fixture.head(), selected);
}

#[gpui_kit::test]
fn a_click_checks_a_task(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("- [ ] One\n- [x] Two\n\nText¦", cx);
    let boxes = fixture.read(|editor| {
        let blocks = editor.frame.blocks.iter();
        let targets = blocks.flat_map(|block| {
            let targets = block.layout.targets.iter();
            targets.map(|(bounds, _)| editor.frame.origin(block) + bounds.center())
        });
        targets.collect::<Vec<_>>()
    });
    assert_eq!(boxes.len(), 2);
    for place in &boxes {
        fixture.click(*place, 1, Modifiers::default());
    }
    assert_eq!(fixture.text(), "- [x] One\n- [ ] Two\n\nText¦");
}

#[gpui_kit::test]
fn the_command_key_opens_a_link(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("One [two](https://a.example) three.\n\n¦", cx);
    let place = fixture.place_of("wo]");
    fixture.click(place, 1, Modifiers::default());
    assert!(fixture.text().contains("[t¦wo]"));
    fixture.press("cmd-down");
    fixture.events.borrow_mut().clear();
    fixture.click(place, 1, Modifiers::command());
    let events = fixture.events.borrow().clone();
    let [EditorEvent::OpenLink(link)] = &events[..] else {
        panic!("{events:?}");
    };
    assert_eq!(link.target, "https://a.example");
    assert!(fixture.text().ends_with('¦'));
}

#[gpui_kit::test]
fn a_click_on_a_mark_reports_the_mark(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("One word and another.\n\n¦", cx);
    fixture.update(|editor, _, cx| {
        let mark = |range, kind| Mark { range, kind };
        let marks = vec![
            mark(0..3, MarkKind::SearchResult),
            mark(4..8, MarkKind::Warning),
        ];
        editor.set_marks(marks, cx);
    });
    for (text, is_mark) in [("ne word", false), ("ord", true), ("nother", false)] {
        let place = fixture.place_of(text);
        fixture.events.borrow_mut().clear();
        fixture.click(place, 1, Modifiers::default());
        let has_event = fixture.events.borrow().contains(&EditorEvent::ShowMark(1));
        assert_eq!(has_event, is_mark, "{text}");
    }
}

#[gpui_kit::test]
fn the_commands_appear_after_a_selection_with_the_mouse(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("One two three.\n\n¦", cx);
    let is_visible = |fixture: &mut Fixture<'_>| {
        fixture.cx.executor().advance_clock(TOOLBAR_DELAY);
        fixture.cx.run_until_parked();
        fixture.update(|editor, _, cx| editor.toolbar(cx).is_some())
    };
    let place = fixture.place_of("wo three");
    fixture.click(place, 1, Modifiers::default());
    assert!(!is_visible(&mut fixture));
    fixture.click(place, 2, Modifiers::default());
    assert!(fixture.update(|editor, _, cx| editor.toolbar(cx).is_none()));
    assert!(is_visible(&mut fixture));
    // The commands stay visible, so the user can add several formats.
    for (button, expected) in [
        ("Bold", "One **¦two¦** three."),
        ("Italic", "One ***¦two¦*** three."),
        ("Bold", "One *¦two¦* three."),
        ("Heading 2", "## One *¦two¦* three."),
        ("Heading 2", "One *¦two¦* three."),
    ] {
        let button = fixture.cx.debug_bounds(button).unwrap().center();
        fixture.click(button, 1, Modifiers::default());
        fixture.cx.run_until_parked();
        assert_eq!(fixture.text(), format!("{expected}\n\n"));
    }
    // The keyboard has its own keys for the commands.
    fixture.press("shift-right");
    assert!(!is_visible(&mut fixture));
}

#[gpui_kit::test]
fn a_wide_code_block_scrolls_to_the_side(cx: &mut TestAppContext) {
    let line = "let a = 1; ".repeat(12);
    let mut fixture = Fixture::new(&format!("¦Text\n\n```rust\n{line}\n```\n"), cx);
    let place = fixture.place_of("let a");
    let scroll = |fixture: &mut Fixture<'_>, x: f32, y: f32| {
        fixture.cx.simulate_event(MouseMoveEvent {
            position: place,
            ..MouseMoveEvent::default()
        });
        fixture.cx.simulate_event(ScrollEvent {
            position: place,
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            ..ScrollEvent::default()
        });
        fixture.read(|editor| editor.flow.scroll_of(2))
    };
    assert_eq!(scroll(&mut fixture, -30., 0.), px(30.));
    assert_eq!(scroll(&mut fixture, 100., 0.), px(0.));
    // The insertion point stays visible inside the block.
    fixture.click(place, 1, Modifiers::default());
    fixture.press("end");
    let offset = fixture.read(|editor| editor.flow.scroll_of(2));
    assert!(offset > px(100.), "{offset:?}");
    let caret = fixture.read(Editor::visible_caret).unwrap();
    assert!(caret.right() < WIDTH, "{caret:?}");
    fixture.press("home");
    assert_eq!(fixture.read(|editor| editor.flow.scroll_of(2)), px(0.));
}

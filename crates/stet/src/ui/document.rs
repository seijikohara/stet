//! The part of the window with the open document.

use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, Context, Entity, Focusable as _,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Pixels, Render,
    Role, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, canvas,
    component::{
        self, ActiveTheme as _, Sizable as _, h_flex, input, menu::PopupMenuItem, tab::TabBar,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use stet_core::library::SearchQuery;
use stet_editor::{Command, Run};

use super::{
    card,
    elements::{icon_button, keep_keyboard},
    find::{Closed, FindBar},
    margin, state_band, status_bar, welcome,
};
use crate::{
    actions::{
        ApplyFinding, Dismiss, Find, FindAndReplace, FindNext, FindPrevious, KeepFinding,
        NextFinding, PreviousFinding,
    },
    assets::IconName,
    model::{Tab, Workspace, WorkspaceEvent},
    settings::Settings,
};

const TAB_WIDTH: f32 = 200.;

/// The tabs, the text, and the margin.
pub struct DocumentPane {
    workspace: Entity<Workspace>,
    find: Option<(Entity<FindBar>, Subscription)>,
    /// The search before. A new search starts with the same text.
    query: SearchQuery,
    /// The part of the tabs that the window shows.
    tabs: ScrollHandle,
    /// The area of the editor, which the margin needs for the places of the marks.
    area: Bounds<Pixels>,
    _subscriptions: [Subscription; 2],
}

impl DocumentPane {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.subscribe_in(&workspace, window, |this, _, event, _, cx| {
                if *event == WorkspaceEvent::Activated {
                    this.close_find(cx);
                    let active = this.workspace.read(cx).active_index();
                    this.tabs.scroll_to_item(active);
                }
                cx.notify();
            }),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
        ];
        Self {
            workspace,
            find: None,
            query: SearchQuery::default(),
            tabs: ScrollHandle::new(),
            area: Bounds::default(),
            _subscriptions: subscriptions,
        }
    }

    fn tab(&self, cx: &App) -> Option<Entity<Tab>> {
        self.workspace.read(cx).active().cloned()
    }

    fn close_find(&mut self, cx: &mut Context<Self>) {
        if let Some((find, _)) = self.find.take() {
            self.query = find.read(cx).query().clone();
        }
        cx.notify();
    }

    fn focus_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tab(cx) {
            tab.read(cx).editor().focus_handle(cx).focus(window, cx);
        }
    }

    /// Opens the search in the document.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((find, _)) = &self.find {
            find.update(cx, |find, cx| find.start(window, cx));
        } else if let Some(tab) = self.tab(cx) {
            let query = self.query.clone();
            let find = cx.new(|cx| FindBar::new(tab, query, window, cx));
            let closed = cx.subscribe_in(&find, window, |this, _, _: &Closed, window, cx| {
                this.close_find(cx);
                this.focus_editor(window, cx);
            });
            self.find = Some((find, closed));
        }
        cx.notify();
    }

    /// Opens the search with the field for the new text.
    fn find_and_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.find.is_some();
        if !was_open {
            self.find(window, cx);
        }
        if let Some((find, _)) = &self.find {
            find.update(cx, |find, cx| find.show_replacement(was_open, window, cx));
        }
    }

    fn step_find(&mut self, distance: isize, window: &mut Window, cx: &mut Context<Self>) {
        match &self.find {
            Some((find, _)) => find.update(cx, |find, cx| find.step(distance, window, cx)),
            None => self.find(window, cx),
        }
    }

    /// Opens the card of the next finding that needs a decision.
    pub fn step_note(&mut self, distance: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab(cx) else {
            return;
        };
        let state = tab.read(cx);
        let caret = state.editor().read(cx).document().selection().head;
        let open = state.open_note();
        let position = |index: usize| (state.notes()[index].finding.range.start, index);
        let from = open.map_or((caret, 0), position);
        let candidates: Vec<usize> = (0..state.notes().len())
            .filter(|index| !state.notes()[*index].is_kept && Some(*index) != open)
            .collect();
        let next = if distance > 0 {
            candidates
                .iter()
                .find(|index| position(**index) >= from)
                .or(candidates.first())
        } else {
            candidates
                .iter()
                .rfind(|index| position(**index) < from)
                .or(candidates.last())
        };
        if let Some(index) = next.copied() {
            Settings::update(cx, |values| values.shows_review = true);
            show_note(&tab, index, window, cx);
        } else if open.is_none() {
            super::notices::inform("The review has no finding in this document", window, cx);
        }
    }

    fn close_card(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.tab(cx) {
            tab.update(cx, |tab, cx| tab.show_note(None, cx));
        }
    }

    fn apply_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab(cx) else {
            return;
        };
        let Some(index) = current_note(&tab, cx) else {
            return;
        };
        tab.update(cx, |tab, cx| tab.suggest(index, cx));
        let note = &tab.read(cx).notes()[index];
        if note.finding.replacements.len() == 1 {
            tab.update(cx, |tab, cx| tab.apply_note(index, 0, window, cx));
            self.focus_editor(window, cx);
        } else {
            // The user selects a text, or writes one.
            show_note(&tab, index, window, cx);
        }
    }

    fn keep_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab(cx) else {
            return;
        };
        if let Some(index) = current_note(&tab, cx) {
            tab.update(cx, |tab, cx| {
                let is_kept = tab.notes()[index].is_kept;
                tab.keep_note(index, !is_kept, cx);
            });
            self.focus_editor(window, cx);
        }
    }

    /// Runs a command of the editor.
    pub fn edit(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tab(cx) {
            let editor = tab.read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.edit(command, window, cx));
            self.focus_editor(window, cx);
        }
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let workspace = self.workspace.read(cx);
        let active = workspace.active_index();
        let count = workspace.tabs().len();
        let tabs: Vec<_> = workspace.tabs().cloned().enumerate().collect();
        let tabs: Vec<_> = tabs
            .into_iter()
            .map(|(index, tab)| Self::render_tab(index, &tab, cx))
            .collect();
        let pane = cx.entity().downgrade();
        let bar = TabBar::new("tabs")
            .children(tabs)
            .selected_index(active)
            .max_width(px(TAB_WIDTH))
            .track_scroll(&self.tabs)
            .on_click(cx.listener(|this, index, _, cx| {
                this.workspace
                    .update(cx, |workspace, cx| workspace.activate(*index, cx));
            }))
            .on_reorder({
                let workspace = self.workspace.clone();
                move |from, to, _, cx| {
                    workspace.update(cx, |workspace, cx| workspace.move_tab(from, to, cx));
                }
            })
            .context_menu(move |index, menu, _, _| {
                let close = |indices: Vec<usize>| {
                    let pane = pane.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        // The window can be closed.
                        let _ = pane.update(cx, |_, cx| {
                            // The positions of the later documents stay correct.
                            for index in indices.iter().rev() {
                                cx.emit(CloseTabRequest(*index));
                            }
                        });
                    }
                };
                let others = (0..count).filter(|other| *other != index).collect();
                menu.item(PopupMenuItem::new("Close").on_click(close(vec![index])))
                    .item(PopupMenuItem::new("Close Others").on_click(close(others)))
            });
        keep_keyboard(div())
            .id("documents")
            .test_support()
            .role(Role::Group)
            .aria_label("Open documents")
            .flex_none()
            .w_full()
            .child(bar)
    }

    fn render_tab(index: usize, tab: &Entity<Tab>, cx: &mut Context<Self>) -> component::tab::Tab {
        let tab = tab.read(cx);
        let (name, is_modified) = (tab.name(), tab.is_modified(cx));
        let label = if is_modified {
            format!("{name}, not saved").into()
        } else {
            name.clone()
        };
        let close = icon_button(("close-tab", index), IconName::X, format!("Close {name}"))
            .xsmall()
            // The tabs are one stop of the Tab key. The Delete keys close the tab instead.
            .tab_stop(false)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(CloseTabRequest(index))));
        let end = h_flex()
            .flex_none()
            .pr_1()
            .gap_1()
            .when(is_modified, |this| {
                this.child(
                    div()
                        .size_1p5()
                        .rounded_full()
                        .bg(cx.theme().muted_foreground),
                )
            })
            .child(
                div()
                    // The tab uses the same press for its selection and for its move.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(close),
            );
        component::tab::Tab::new()
            .label(name)
            .aria_label(label)
            .suffix(end)
            .on_aux_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.is_middle_click() {
                    cx.emit(CloseTabRequest(index));
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if !keystroke.modifiers.modified()
                    && matches!(keystroke.key.as_str(), "backspace" | "delete")
                {
                    cx.stop_propagation();
                    // The closed tab cannot keep the keyboard.
                    this.focus_editor(window, cx);
                    cx.emit(CloseTabRequest(index));
                }
            }))
    }

    /// Shows the text with the marks and the card above its margin.
    fn render_editor(&self, tab: &Entity<Tab>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = tab.read(cx);
        let notes = 0..state.visible_notes(cx).len();
        let positions = state.editor().read(cx).mark_positions();
        let places = margin::place(positions, notes, self.area.size.width);
        let open = state.open_note();
        let card = open.and_then(|open| {
            let position = positions.iter().find(|position| position.index == open)?;
            Some(card::render(
                tab,
                position,
                &places,
                open,
                self.area.size,
                cx,
            ))
        });
        let editor = state.editor().clone();
        let marks: Vec<AnyElement> = places
            .into_iter()
            .map(|place| self.render_mark(place, tab, cx))
            .collect();
        let this = cx.weak_entity();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(forward_menu(div().size_full()).child(editor))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        // The window can be closed.
                        let _ = this.update(cx, |this, cx| {
                            if this.area != bounds {
                                this.area = bounds;
                                cx.notify();
                            }
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(marks)
            .children(card)
    }

    fn render_mark(
        &self,
        place: margin::Placement,
        tab: &Entity<Tab>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = tab.read(cx);
        let note = &state.notes()[place.index];
        let is_open = state.open_note() == Some(place.index);
        let color = margin::color(note.is_kept, cx);
        let tab = tab.clone();
        div()
            .id(("mark", place.index))
            .test_support()
            .role(Role::Button)
            .aria_label(note.finding.reason.clone())
            .absolute()
            .left(px(place.left))
            .top(px(place.top))
            .size(px(margin::MARK_SIZE))
            .rounded(cx.theme().radius)
            .occlude()
            .cursor_pointer()
            .when(is_open, |this| this.bg(color.opacity(0.12)))
            .hover(|this| this.bg(color.opacity(0.12)))
            .child(margin::mark(note.kind(), color))
            .on_click(move |_, _, cx| {
                tab.update(cx, |tab, cx| {
                    tab.show_note((!is_open).then_some(place.index), cx);
                });
            })
            .into_any_element()
    }
}

/// The user wants to close the document at this position.
#[derive(Clone, Copy, Debug)]
pub struct CloseTabRequest(pub usize);

impl gpui_kit::EventEmitter<CloseTabRequest> for DocumentPane {}

/// Selects the text of a finding, and opens its card.
pub fn show_note(tab: &Entity<Tab>, index: usize, window: &mut Window, cx: &mut App) {
    let state = tab.read(cx);
    let Some(note) = state.notes().get(index) else {
        return;
    };
    let (range, editor) = (note.finding.range.clone(), state.editor().clone());
    editor.update(cx, |editor, cx| editor.reveal(range, window, cx));
    tab.update(cx, |tab, cx| tab.show_note(Some(index), cx));
}

/// Returns the finding with an open card, or the one at the insertion point.
fn current_note(tab: &Entity<Tab>, cx: &App) -> Option<usize> {
    let state = tab.read(cx);
    let caret = state.editor().read(cx).document().selection().head;
    state.open_note().or_else(|| {
        state.visible_notes(cx).into_iter().find(|index| {
            let range = &state.notes()[*index].finding.range;
            (range.start..=range.end).contains(&caret)
        })
    })
}

/// Adds the commands for the text of the document to the window.
pub fn add_commands<E: InteractiveElement>(
    pane: &Entity<DocumentPane>,
    element: E,
    window: &Window,
) -> E {
    let on = |run: fn(&mut DocumentPane, &mut Window, &mut Context<DocumentPane>)| {
        window.handler_for(pane, run)
    };
    macro_rules! commands {
        ($element:expr, $($action:ident => $run:expr),+ $(,)?) => {{
            let element = $element;
            $(let element = {
                let run = on($run);
                element.on_action(move |_: &$action, window, cx| run(window, cx))
            };)+
            element
        }};
    }
    let element = commands!(element,
        Find => DocumentPane::find,
        FindAndReplace => DocumentPane::find_and_replace,
        FindNext => |this, window, cx| this.step_find(1, window, cx),
        FindPrevious => |this, window, cx| this.step_find(-1, window, cx),
        NextFinding => |this, window, cx| this.step_note(1, window, cx),
        PreviousFinding => |this, window, cx| this.step_note(-1, window, cx),
        ApplyFinding => DocumentPane::apply_note,
        KeepFinding => DocumentPane::keep_note,
    );
    let element = commands!(element, Dismiss => |this, _, cx| this.close_card(cx));
    let edit = window.listener_for(pane, |this, Run(command): &Run, window, cx| {
        this.edit(command.clone(), window, cx);
    });
    element.on_action(edit)
}

/// Lets the Edit menu work in the editor. The menu has the actions of the text fields.
fn forward_menu<E: InteractiveElement>(element: E) -> E {
    macro_rules! forward {
        ($element:expr, $($action:path => $target:expr),+ $(,)?) => {
            $element$(.on_action(|_: &$action, window: &mut Window, cx: &mut App| {
                window.dispatch_action(Box::new($target), cx);
            }))+
        };
    }
    forward!(element,
        input::Undo => Run(Command::Undo),
        input::Redo => Run(Command::Redo),
        input::Cut => stet_editor::Cut,
        input::Copy => stet_editor::Copy,
        input::Paste => stet_editor::Paste,
        input::SelectAll => stet_editor::SelectAll,
    )
}

impl Render for DocumentPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(tab) = self.tab(cx) else {
            return welcome::render(&self.workspace, cx).into_any_element();
        };
        let has_tabs = self.workspace.read(cx).tabs().len() > 1;
        v_flex()
            .size_full()
            .when(has_tabs, |this| this.child(self.render_tabs(cx)))
            .children(self.find.as_ref().map(|(find, _)| find.clone()))
            .children(state_band::render(&tab, cx))
            .child(self.render_editor(&tab, cx))
            .child(status_bar::render(&tab, cx))
            .into_any_element()
    }
}

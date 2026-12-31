//! The left side of the window: the files, the search in them, and their problems.

mod files;
mod problems;
mod search;

use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        v_flex,
    },
    div,
};

use self::{files::Files, problems::Problems, search::Search};
use super::{
    elements::{page_tabs, reading},
    list::call,
};
use crate::{
    actions::OpenFolder, assets::IconName, format, model::Workspace, settings::Settings,
    theme::BODY,
};

/// The menu shows this number of folders. The list of folders contains all of them.
const MENU_LENGTH: usize = 8;

/// A page of the sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarPage {
    #[default]
    Files,
    Search,
    Problems,
}

pub struct Sidebar {
    workspace: Entity<Workspace>,
    page: SidebarPage,
    files: Entity<Files>,
    search: Entity<Search>,
    problems: Entity<Problems>,
    _subscription: Subscription,
}

impl Sidebar {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            page: SidebarPage::default(),
            files: cx.new(|cx| Files::new(workspace.clone(), cx)),
            search: cx.new(|cx| Search::new(workspace.clone(), window, cx)),
            problems: cx.new(|cx| Problems::new(workspace.clone(), cx)),
            _subscription: cx.observe(&workspace, |_, _, cx| cx.notify()),
            workspace,
        }
    }

    /// Shows a page, and moves the keyboard to it.
    pub fn show(&mut self, page: SidebarPage, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        match page {
            SidebarPage::Files => self.files.focus_handle(cx).focus(window, cx),
            SidebarPage::Search => {
                self.search
                    .update(cx, |search, cx| search.start(window, cx));
            }
            SidebarPage::Problems => self.problems.focus_handle(cx).focus(window, cx),
        }
        cx.notify();
    }

    /// Returns whether the list of files has the keyboard.
    pub fn is_in_files(&self, window: &Window, cx: &App) -> bool {
        self.files.focus_handle(cx).is_focused(window)
    }

    fn render_folder(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let workspace = self.workspace.read(cx);
        let current = workspace.folder().map(std::path::Path::to_owned);
        let name = current.as_deref().map(format::name).unwrap_or_default();
        let view = cx.entity();
        Button::new("folder")
            .ghost()
            .w_full()
            .accessibility_label(format!("Folder {name}"))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_1p5()
                    .text_size(BODY)
                    .child(div().min_w_0().truncate().font_semibold().child(name))
                    .child(
                        Icon::new(IconName::ChevronsUpDown)
                            .xsmall()
                            .flex_none()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .dropdown_menu(move |menu, _, cx| {
                let folders = Settings::get(cx).folders.iter().take(MENU_LENGTH);
                let menu = folders.fold(menu, |menu, folder| {
                    let path = folder.clone();
                    menu.item(
                        PopupMenuItem::new(format::path(folder))
                            .checked(Some(folder) == current.as_ref())
                            .on_click(call(&view, move |this: &mut Self, _, cx| {
                                let path = path.clone();
                                this.workspace.update(cx, |workspace, cx| {
                                    workspace.open_folder(path, cx);
                                });
                            })),
                    )
                });
                let menu = if menu.is_empty() {
                    menu
                } else {
                    menu.separator()
                };
                menu.menu("Open Folder…", Box::new(OpenFolder))
            })
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_reading, is_open) = {
            let workspace = self.workspace.read(cx);
            (workspace.is_reading(), workspace.folder().is_some())
        };
        let view = cx.entity();
        let tabs = page_tabs(
            "Pages of the sidebar",
            &[
                (SidebarPage::Files, "Files"),
                (SidebarPage::Search, "Search"),
                (SidebarPage::Problems, "Problems"),
            ],
            self.page,
            move |page, window, cx| view.update(cx, |this, cx| this.show(page, window, cx)),
        );
        let content = if is_reading && !is_open {
            reading("Reading the folder…", cx).into_any_element()
        } else {
            match self.page {
                SidebarPage::Files => self.files.clone().into_any_element(),
                SidebarPage::Search => self.search.clone().into_any_element(),
                SidebarPage::Problems => self.problems.clone().into_any_element(),
            }
        };
        v_flex()
            .id("sidebar")
            .size_full()
            .text_color(cx.theme().sidebar_foreground)
            .child(
                v_flex()
                    .flex_none()
                    .px_2()
                    .pb_2()
                    .gap_1()
                    .child(self.render_folder(cx))
                    .child(tabs.px_2()),
            )
            .child(div().flex_1().min_h_0().child(content))
    }
}

//! The page without a document.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::{
        ActiveTheme as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px, relative,
};

use super::elements::{Placeholder, caption, quiet_icon};
use crate::{
    actions::{GoToFile, NewDocument, OpenFile, OpenFolder, WINDOW_CONTEXT, dispatch},
    assets::IconName,
    format,
    model::Workspace,
    settings::Settings,
    theme::{BODY, TITLE},
};

const WIDTH: f32 = 480.;
/// The list of folders contains the other folders.
const LIST_LENGTH: usize = 6;

/// Shows what the user can open.
pub fn render(workspace: &Entity<Workspace>, cx: &App) -> AnyElement {
    if workspace.read(cx).folder().is_some() {
        return Placeholder::new(IconName::FileText, "No document is open")
            .explanation("Select a file on the left, or create a document.")
            .action(
                Button::new("go-to-file")
                    .outline()
                    .label("Go to file…")
                    .tooltip_with_action("Search the files", &GoToFile, Some(WINDOW_CONTEXT))
                    .on_click(dispatch(GoToFile)),
            )
            .action(
                Button::new("new-document")
                    .primary()
                    .label("New document")
                    .tooltip_with_action("Create a document", &NewDocument, Some(WINDOW_CONTEXT))
                    .on_click(dispatch(NewDocument)),
            )
            .render(cx)
            .into_any_element();
    }
    start(workspace, cx)
}

fn start(workspace: &Entity<Workspace>, cx: &App) -> AnyElement {
    let folders: Vec<PathBuf> = Settings::get(cx)
        .folders
        .iter()
        .take(LIST_LENGTH)
        .cloned()
        .collect();
    let recent = (!folders.is_empty()).then(|| {
        v_flex()
            .gap_1()
            .child(caption("Recent folders", cx).px_2())
            .children(
                folders
                    .into_iter()
                    .enumerate()
                    .map(|(index, folder)| folder_row(workspace, index, folder, cx)),
            )
    });
    let theme = cx.theme();
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .p_6()
        .child(
            v_flex()
                .w_full()
                .max_w(px(WIDTH))
                .gap_6()
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .id("title")
                                .role(Role::Heading)
                                .text_size(TITLE)
                                .font_semibold()
                                .child("Open a folder with documents"),
                        )
                        .child(
                            div()
                                .text_size(BODY)
                                .line_height(relative(1.5))
                                .text_color(theme.muted_foreground)
                                .child(
                                    "Drop a folder or a Markdown file on this window. Stet reviews \
                                     your text, and puts its marks in the margin.",
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new("open-folder")
                                .primary()
                                .icon(IconName::FolderOpen)
                                .label("Open folder…")
                                .tooltip_with_action(
                                    "Open a folder",
                                    &OpenFolder,
                                    Some(WINDOW_CONTEXT),
                                )
                                .on_click(dispatch(OpenFolder)),
                        )
                        .child(
                            Button::new("open-file")
                                .outline()
                                .label("Open file…")
                                .tooltip_with_action(
                                    "Open a Markdown file",
                                    &OpenFile,
                                    Some(WINDOW_CONTEXT),
                                )
                                .on_click(dispatch(OpenFile)),
                        )
                        .child(
                            Button::new("new-document")
                                .outline()
                                .label("New document")
                                .tooltip_with_action(
                                    "Create a document",
                                    &NewDocument,
                                    Some(WINDOW_CONTEXT),
                                )
                                .on_click(dispatch(NewDocument)),
                        ),
                )
                .children(recent),
        )
        .into_any_element()
}

fn folder_row(
    workspace: &Entity<Workspace>,
    index: usize,
    folder: PathBuf,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let name = format::name(&folder);
    let location = folder.parent().map(format::path).unwrap_or_default();
    let workspace = workspace.clone();
    h_flex()
        .id(("folder", index))
        .test_support()
        .role(Role::Button)
        .aria_label(format!("Open {name}"))
        .h_8()
        .px_2()
        .gap_2()
        .rounded(theme.radius)
        .text_size(BODY)
        .hover(|this| this.bg(theme.list_hover))
        .child(quiet_icon(IconName::Folder, cx))
        .child(div().flex_none().max_w_1_2().truncate().child(name))
        .child(caption(location, cx).min_w_0().truncate())
        .on_click(move |_, _, cx| open(&workspace, &folder, cx))
}

fn open(workspace: &Entity<Workspace>, folder: &Path, cx: &mut App) {
    workspace.update(cx, |workspace, cx| {
        workspace.open_folder(folder.to_owned(), cx);
    });
}

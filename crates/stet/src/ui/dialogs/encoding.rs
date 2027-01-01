//! The question about the encoding of a file.

use std::path::Path;

use gpui_kit::{
    App, Entity, InteractiveElement as _, ParentElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _,
        button::Button,
        dialog::{DialogEntrance, DialogFooter},
        h_flex, v_flex,
    },
    div, px, relative, text,
};

use super::{WIDTH, cancel};
use crate::{
    format,
    model::{
        Workspace,
        workspace::{Preview, Target},
    },
    theme::BODY,
};

/// Shows the text of a file in each possible encoding, and opens the file in the encoding
/// that the user selects.
pub fn ask(
    workspace: &Entity<Workspace>,
    path: &Path,
    target: &Target,
    previews: &[Preview],
    window: &mut Window,
    cx: &mut App,
) {
    let title = format!("Select the encoding of {}", format::name(path));
    let (workspace, path) = (workspace.downgrade(), path.to_owned());
    let (target, previews) = (target.clone(), previews.to_vec());
    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme();
        let versions = previews.iter().enumerate().map(|(index, preview)| {
            let (workspace, path, target) = (workspace.clone(), path.clone(), target.clone());
            let known = preview.known.clone();
            let label = known.encoding.label();
            v_flex()
                .id(("version", index))
                .gap_2()
                .child(
                    h_flex()
                        .justify_between()
                        .child(div().text_size(BODY).font_medium().child(text!(label)))
                        .child(
                            Button::new(("encoding", index))
                                .outline()
                                .small()
                                .label(format!("Open as {label}"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let (path, target) = (path.clone(), target.clone());
                                    let known = known.clone();
                                    // The window can be closed.
                                    let _ = workspace.update(cx, |workspace, cx| {
                                        workspace.open_file_as(path, known, target, window, cx);
                                    });
                                }),
                        ),
                )
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(theme.radius)
                        .bg(theme.muted)
                        .text_size(BODY)
                        .line_height(relative(1.5))
                        .child(text!(preview.text.clone())),
                )
        });
        dialog
            .title(title.clone())
            .w(px(WIDTH))
            .entrance(DialogEntrance::FadeSlide)
            .child(
                v_flex()
                    .gap_4()
                    .child(
                        div()
                            .text_size(BODY)
                            .line_height(relative(1.5))
                            .child(text!(
                                "Stet is not sure about the encoding of the file. Select the \
                                 correct text. If no text is correct, convert the file to UTF-8 \
                                 in another app."
                            )),
                    )
                    .children(versions),
            )
            .footer(DialogFooter::new().child(div().flex_none().child(cancel())))
    });
}

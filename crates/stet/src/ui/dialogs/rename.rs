//! The dialog that renames a file, and shows the documents whose links change.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, WindowExt as _,
        button::Button,
        dialog::DialogEntrance,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, px, text,
};
use stet_core::{
    Control,
    library::{FileKind, Rename},
};

use super::{Perform, WIDTH, footer};
use crate::{
    assets::IconName,
    format,
    model::{Workspace, workspace::explain_uncertain},
    theme::BODY,
    ui::elements::{button_caption, caption, focus_field, quiet_icon},
};

/// The pause of the keyboard before the app searches for links.
const PLAN_DELAY: Duration = Duration::from_millis(120);
const LIST_HEIGHT: f32 = 168.;

/// The new name, and the changes that it needs.
struct RenameForm {
    workspace: Entity<Workspace>,
    path: PathBuf,
    input: Entity<InputState>,
    /// The changes for the current name. An empty text means that the app still searches
    /// for them, or that the name is the old one.
    plan: Result<Rename, SharedString>,
    task: Task<()>,
    _subscription: Subscription,
}

impl RenameForm {
    fn new(
        workspace: Entity<Workspace>,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = format::name(&path);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        Self {
            _subscription: cx.subscribe(&input, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.search(cx);
                }
            }),
            workspace,
            path,
            input,
            plan: Err(SharedString::default()),
            task: Task::ready(()),
        }
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let name = self.input.read(cx).value();
        self.task = Task::ready(());
        self.plan = Err(SharedString::default());
        cx.notify();
        let to = match target(&self.path, self.path.is_dir(), name.trim()) {
            Ok(Some(to)) => to,
            Ok(None) => return,
            Err(problem) => {
                self.plan = Err(problem.into());
                return;
            }
        };
        let Some(index) = self.workspace.read(cx).index().cloned() else {
            return;
        };
        let from = self.path.clone();
        self.task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PLAN_DELAY).await;
            let searching =
                cx.background_spawn(async move { index.rename(&from, &to, &Control::default()) });
            let plan = searching.await;
            // The user can close the dialog.
            let _ = this.update(cx, |this, cx| {
                this.plan = plan.map_err(|error| error.to_string().into());
                cx.notify();
            });
        });
    }
}

/// Returns the new path, or nothing for the name that the file has already.
fn target(path: &Path, is_folder: bool, name: &str) -> Result<Option<PathBuf>, &'static str> {
    if name.is_empty() || name == "." || name == ".." {
        return Err("Type a name");
    }
    if name.contains(['/', ':']) {
        return Err("A name must not contain / or :");
    }
    let mut to = path.with_file_name(name);
    // Without its extension, the file would disappear from the list. The end of a name
    // such as "Release 1.2" is not an extension.
    if !is_folder
        && FileKind::of(&to) != FileKind::of(path)
        && let Some(extension) = path.extension()
    {
        to = path.with_file_name(format!("{name}.{}", extension.to_string_lossy()));
    }
    Ok((to != path).then_some(to))
}

impl Render for RenameForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let explanation = match &self.plan {
            Ok(plan) if plan.edits.is_empty() => {
                let text = if plan.uncertain.is_empty() {
                    "No document links to this file."
                } else {
                    "Stet changes no links."
                };
                caption(text, cx).into_any_element()
            }
            Ok(plan) => {
                let index = self.workspace.read(cx).index();
                let rows = plan.edits.iter().enumerate().map(|(position, edit)| {
                    let name = index.map_or_else(
                        || format::path(&edit.path),
                        |index| index.relative(&edit.path),
                    );
                    h_flex()
                        .id(("edit", position))
                        .h_7()
                        .gap_2()
                        .text_size(BODY)
                        .child(quiet_icon(IconName::FileText, cx).flex_none())
                        .child(div().flex_1().min_w_0().truncate().child(text!(name)))
                        .child(caption(format::count(edit.replacements.len(), "link"), cx))
                });
                v_flex()
                    .gap_1()
                    .child(caption(
                        format!(
                            "Stet also changes the links in {}.",
                            format::count(plan.edits.len(), "document")
                        ),
                        cx,
                    ))
                    .child(
                        div()
                            .id("changes")
                            .max_h(px(LIST_HEIGHT))
                            .overflow_y_scroll()
                            .px_3()
                            .py_1()
                            .rounded(theme.radius)
                            .bg(theme.muted)
                            .children(rows),
                    )
                    .into_any_element()
            }
            Err(problem) if problem.is_empty() => {
                caption("Stet also changes the links to this file.", cx).into_any_element()
            }
            Err(problem) => caption(problem.clone(), cx)
                .text_color(theme.red)
                .into_any_element(),
        };
        let uncertain = self.plan.as_ref().ok();
        let uncertain = uncertain.and_then(|plan| explain_uncertain(&plan.uncertain, false));
        v_flex()
            .gap_3()
            .child(Input::new(&self.input).aria_label("Name"))
            .child(explanation)
            .children(uncertain.map(|text| {
                button_caption(text.clone(), cx)
                    .id("uncertain")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(text)
            }))
    }
}

/// Asks for the new name of a file or a folder.
pub fn open(
    workspace: &Entity<Workspace>,
    path: PathBuf,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let title = format!("Rename {}", format::name(&path));
    let form = cx.new(|cx| RenameForm::new(workspace.clone(), path, window, cx));
    let input = form.read(cx).input.clone();
    // Most users keep the extension.
    let stem = format::stem(&form.read(cx).path).len();
    let accepted = form.clone();
    let rename: Perform = Rc::new(move |window, cx| {
        accepted.update(cx, |form, cx| {
            let Ok(plan) = form.plan.clone() else {
                return false;
            };
            form.workspace
                .update(cx, |workspace, cx| workspace.rename(plan, window, cx));
            true
        })
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let is_ready = form.read(cx).plan.is_ok();
        let on_key = rename.clone();
        dialog
            .title(title.clone())
            .w(px(WIDTH))
            .entrance(DialogEntrance::FadeSlide)
            .child(form.clone())
            .on_ok(move |_, window, cx| on_key(window, cx))
            .footer(footer(
                None,
                Button::new("rename").label("Rename").disabled(!is_ready),
                rename.clone(),
            ))
    });
    // The dialog takes the focus when it appears for the first time.
    window.defer(cx, move |window, cx| {
        focus_field(&input, 0..stem, window, cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_path_keeps_the_extension() {
        let path = Path::new("/docs/start.md");
        let to = |name: &str| target(path, false, name);
        assert_eq!(to("begin"), Ok(Some("/docs/begin.md".into())));
        assert_eq!(
            to("begin.markdown"),
            Ok(Some("/docs/begin.markdown".into()))
        );
        assert_eq!(to("start.md"), Ok(None));
        assert_eq!(to("start"), Ok(None));
        assert!(to("").is_err());
        assert!(to("a/b").is_err());
    }

    #[test]
    fn a_point_in_the_name_is_not_the_start_of_an_extension() {
        let to = |path: &str, is_folder, name: &str| {
            target(Path::new(path), is_folder, name).map(|to| to.unwrap().display().to_string())
        };
        let file = |path, name| to(path, false, name).unwrap();
        assert_eq!(file("/start.md", "Release 1.2"), "/Release 1.2.md");
        assert_eq!(file("/start.markdown", "v2.txt"), "/v2.txt.markdown");
        assert_eq!(file("/start.md", "Release 1.2.MD"), "/Release 1.2.MD");
        assert_eq!(file("/plan.png", "Plan 1.2"), "/Plan 1.2.png");
        assert_eq!(file("/plan.png", "plan.jpg"), "/plan.jpg");
        assert_eq!(to("/v1.2", true, "docs").unwrap(), "/docs");
        assert_eq!(to("/docs", true, "v1.2").unwrap(), "/v1.2");
    }
}

//! The lists that a user can search: commands, files, headings, and folders.

use std::{path::Path, sync::Arc};

use gpui_kit::{Context, WeakEntity, Window};
use stet_core::library::{FileKind, Index};
use stet_editor::{Command, InlineFormat, Run, Side};

use super::{
    Shell,
    palette::{self, Entry},
    panel::heading_title,
};
use crate::{
    actions::{
        About, ApplyFinding, CloseTab, ConvertToUtf8, CopyHtml, CopyPlainText, ExportHtml,
        ExportPdf, Find, FindAndReplace, GoToFile, GoToHeading, KeepFinding, LargerText,
        NewDocument, NextFinding, OpenFile, OpenFolder, PreviousFinding, Print, Refresh, Rename,
        ResetTextSize, Save, SaveAs, ShowFiles, ShowFindings, ShowInFinder, ShowLinks, ShowOutline,
        ShowProblems, ShowSearch, ShowSettings, SmallerText, SwitchFolder, ToggleFocusMode,
        TogglePanel, ToggleReview, ToggleSidebar, UndoFileChanges,
    },
    assets::IconName,
    format,
    model::{Workspace, workspace::Target},
    settings::Settings,
};

impl Shell {
    /// Shows all commands that work now.
    pub(super) fn show_commands(&self, window: &mut Window, cx: &mut Context<Self>) {
        let has_document = self.workspace().read(cx).active().is_some();
        palette::open("Search the commands", commands(has_document), window, cx);
    }

    /// Shows the documents of the folder. The recent ones come first.
    pub(super) fn show_files(&self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.workspace().read(cx);
        let Some(index) = workspace.index().cloned() else {
            window.dispatch_action(Box::new(OpenFolder), cx);
            return;
        };
        // The user goes to another document, so the open one is not the first.
        let active = workspace.active().map(|tab| tab.read(cx).path().to_owned());
        let recent: Vec<Arc<Path>> = workspace
            .recent()
            .iter()
            .filter(|path| active.as_deref() != Some(path))
            .cloned()
            .collect();
        let workspace = self.workspace().downgrade();
        let find = move |query: &str| {
            index
                .find_files(query, FileKind::Markdown, &recent, palette::VISIBLE_LIMIT)
                .into_iter()
                .map(|found| file_entry(&index, &found.path, &workspace))
                .collect()
        };
        palette::open_search("Go to a document", find, window, cx);
    }

    /// Shows the headings of the document.
    pub(super) fn show_headings(&self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        let Some(tab) = workspace.read(cx).active() else {
            return;
        };
        let entries = tab
            .read(cx)
            .page()
            .headings
            .iter()
            .map(|heading| {
                let (workspace, start) = (workspace.clone(), heading.range.start);
                Entry::call(
                    "Headings",
                    IconName::Heading,
                    heading_title(heading),
                    move |window, cx| {
                        workspace.update(cx, |workspace, cx| {
                            workspace.show_target(Target::Range(start..start), window, cx);
                        });
                    },
                )
                .detail("#".repeat(usize::from(heading.level)))
            })
            .collect();
        palette::open("Go to a heading", entries, window, cx);
    }

    /// Shows the known folders.
    pub(super) fn show_folders(&self, window: &mut Window, cx: &mut Context<Self>) {
        const GROUP: &str = "Another folder";
        let workspace = self.workspace();
        let current = workspace.read(cx).folder().map(Path::to_owned);
        let known = Settings::get(cx).folders.iter().map(|folder| {
            let (workspace, path) = (workspace.clone(), folder.clone());
            Entry::call(
                "Folders",
                IconName::Folder,
                format::name(folder),
                move |_, cx| {
                    let path = path.clone();
                    workspace.update(cx, |workspace, cx| workspace.open_folder(path, cx));
                },
            )
            .detail(folder.parent().map(format::path).unwrap_or_default())
            .checked(Some(folder) == current.as_ref())
        });
        let open = Entry::action(GROUP, IconName::FolderOpen, "Open folder…", OpenFolder);
        let entries = known.chain([open]).collect();
        palette::open("Switch to a folder", entries, window, cx);
    }
}

fn file_entry(index: &Index, path: &Arc<Path>, workspace: &WeakEntity<Workspace>) -> Entry {
    let (workspace, target) = (workspace.clone(), path.to_path_buf());
    let folder = path.parent().map(|folder| index.relative(folder));
    Entry::call(
        "Documents",
        IconName::FileText,
        format::name(path),
        move |window, cx| {
            let target = target.clone();
            // The window can be closed.
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.open_file(target, Target::Unchanged, window, cx);
            });
        },
    )
    .detail(folder.unwrap_or_default())
}

fn commands(has_document: bool) -> Vec<Entry> {
    use IconName as Icon;
    const FILE: &str = "File";
    const REVIEW: &str = "Review";
    const FORMAT: &str = "Format";
    const VIEW: &str = "View";
    const APP: &str = "Stet";
    let format = |icon, name, command| Entry::action(FORMAT, icon, name, Run(command));
    let mut entries = vec![
        Entry::action(FILE, Icon::FilePlus, "New document", NewDocument),
        Entry::action(FILE, Icon::Search, "Go to file…", GoToFile),
        Entry::action(FILE, Icon::File, "Open file…", OpenFile),
        Entry::action(FILE, Icon::FolderOpen, "Open folder…", OpenFolder),
        Entry::action(FILE, Icon::Folder, "Switch folder…", SwitchFolder),
    ];
    if has_document {
        entries.extend([
            Entry::action(FILE, Icon::Save, "Save", Save),
            Entry::action(FILE, Icon::Save, "Save as…", SaveAs),
            Entry::action(FILE, Icon::Pencil, "Rename…", Rename),
            Entry::action(FILE, Icon::Folder, "Show in Finder", ShowInFinder),
            Entry::action(FILE, Icon::FileText, "Convert to UTF-8", ConvertToUtf8),
            Entry::action(FILE, Icon::Code, "Export as HTML…", ExportHtml),
            Entry::action(FILE, Icon::FileText, "Export as PDF…", ExportPdf),
            Entry::action(FILE, Icon::File, "Print…", Print),
            Entry::action(FILE, Icon::Copy, "Copy as HTML", CopyHtml),
            Entry::action(FILE, Icon::Copy, "Copy as plain text", CopyPlainText),
            Entry::action(FILE, Icon::X, "Close document", CloseTab),
            Entry::action(REVIEW, Icon::ChevronDown, "Next finding", NextFinding),
            Entry::action(REVIEW, Icon::ChevronUp, "Previous finding", PreviousFinding),
            Entry::action(REVIEW, Icon::Check, "Apply", ApplyFinding),
            Entry::action(REVIEW, Icon::Undo2, "Stet", KeepFinding),
            Entry::action(REVIEW, Icon::SpellCheck, "Show or hide marks", ToggleReview),
            format(Icon::Bold, "Bold", Command::Format(InlineFormat::Strong)),
            format(
                Icon::Italic,
                "Italic",
                Command::Format(InlineFormat::Emphasis),
            ),
            format(Icon::Code, "Code", Command::Format(InlineFormat::Code)),
            format(
                Icon::Strikethrough,
                "Strikethrough",
                Command::Format(InlineFormat::Strikethrough),
            ),
            format(Icon::Link, "Link", Command::Link),
            format(Icon::ListTodo, "Task", Command::Task),
            format(Icon::Table, "Insert row below", Command::Row(Side::After)),
            format(
                Icon::Table,
                "Insert column after",
                Command::Column(Side::After),
            ),
            format(Icon::Table, "Delete row", Command::DeleteRow),
            format(Icon::Table, "Delete column", Command::DeleteColumn),
            format(Icon::Table, "Align table columns", Command::AlignTable),
            Entry::action(VIEW, Icon::Heading, "Go to heading…", GoToHeading),
            Entry::action(VIEW, Icon::Search, "Find in this document", Find),
            Entry::action(VIEW, Icon::Pencil, "Find and replace…", FindAndReplace),
            Entry::action(VIEW, Icon::ListTree, "Outline", ShowOutline),
            Entry::action(VIEW, Icon::Link, "Links", ShowLinks),
            Entry::action(VIEW, Icon::SpellCheck, "Findings", ShowFindings),
            Entry::action(VIEW, Icon::PanelRight, "Show or hide panel", TogglePanel),
            Entry::action(VIEW, Icon::Focus, "Focus mode", ToggleFocusMode),
        ]);
    }
    entries.extend([
        Entry::action(FILE, Icon::Undo2, "Undo changes of files", UndoFileChanges),
        Entry::action(VIEW, Icon::FileText, "Files", ShowFiles),
        Entry::action(VIEW, Icon::FolderSearch, "Search in folder", ShowSearch),
        Entry::action(VIEW, Icon::CircleAlert, "Problems", ShowProblems),
        Entry::action(VIEW, Icon::PanelLeft, "Show or hide sidebar", ToggleSidebar),
        Entry::action(VIEW, Icon::Plus, "Larger text", LargerText),
        Entry::action(VIEW, Icon::Minus, "Smaller text", SmallerText),
        Entry::action(VIEW, Icon::Undo2, "Original text size", ResetTextSize),
        Entry::action(VIEW, Icon::RefreshCw, "Refresh", Refresh),
        Entry::action(APP, Icon::Settings, "Settings…", ShowSettings),
        Entry::action(APP, Icon::CircleAlert, "About Stet", About),
    ]);
    entries
}

//! Commands, key bindings, and menus.

use gpui_kit::{
    Action, App, ClickEvent, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window, actions,
    component::input,
};
use stet_editor::{Command, InlineFormat, Run, Side};

/// The key context of the main window.
pub const WINDOW_CONTEXT: &str = "Stet";
/// The key context of a list with rows that the user can select.
pub const LIST_CONTEXT: &str = "StetList";
/// The key context of a group of choices, such as the pages of the sidebar.
pub const CHOICE_CONTEXT: &str = "StetChoice";
/// The key context of the search above a document.
pub const FIND_CONTEXT: &str = "StetFind";

/// The website of the project.
pub const WEBSITE: &str = env!("CARGO_PKG_REPOSITORY");

actions!(
    stet,
    [
        /// Shows the version of the app.
        About,
        /// Shows the settings.
        ShowSettings,
        /// Closes the app.
        Quit,
        /// Hides the window.
        Hide,
        /// Hides the windows of all other apps.
        HideOthers,
        /// Shows the windows of all apps.
        ShowAll,
        /// Opens the website of the project.
        OpenWebsite,
        /// Creates a document.
        NewDocument,
        /// Opens files.
        OpenFile,
        /// Opens a folder.
        OpenFolder,
        /// Selects a folder from the list of the last ones.
        SwitchFolder,
        /// Writes the document to its file.
        Save,
        /// Writes the document to another file.
        SaveAs,
        /// Gives the file another name.
        Rename,
        /// Shows the file in the Finder.
        ShowInFinder,
        /// Changes the encoding of the document to UTF-8.
        ConvertToUtf8,
        /// Writes the document as a web page.
        ExportHtml,
        /// Writes the document as a PDF file.
        ExportPdf,
        /// Prints the document.
        Print,
        /// Copies the document or the selection with its formats.
        CopyHtml,
        /// Copies the document or the selection without marks.
        CopyPlainText,
        /// Closes the document.
        CloseTab,
        /// Closes the window.
        CloseWindow,
        /// Moves the window to the Dock.
        Minimize,
        /// Resizes the window to fit the screen.
        Zoom,
        /// Searches in the document.
        Find,
        /// Searches in the document, and replaces the results.
        FindAndReplace,
        /// Restores the files that the last command changed.
        UndoFileChanges,
        /// Shows the next result of the search.
        FindNext,
        /// Shows the previous result of the search.
        FindPrevious,
        /// Closes the search or the card.
        Dismiss,
        /// Reads the folder again.
        Refresh,
        /// Shows the files of the folder.
        ShowFiles,
        /// Searches in all files.
        ShowSearch,
        /// Shows the broken links of the folder.
        ShowProblems,
        /// Shows the headings of the document.
        ShowOutline,
        /// Shows the links from and to the document.
        ShowLinks,
        /// Shows the findings of the review.
        ShowFindings,
        /// Shows or hides the sidebar.
        ToggleSidebar,
        /// Shows or hides the panel.
        TogglePanel,
        /// Shows or hides the marks of the review.
        ToggleReview,
        /// Fades all paragraphs except the current one.
        ToggleFocusMode,
        /// Makes the text larger.
        LargerText,
        /// Makes the text smaller.
        SmallerText,
        /// Selects the original size of the text.
        ResetTextSize,
        /// Shows all commands.
        ShowCommands,
        /// Selects a file by its name.
        GoToFile,
        /// Selects a heading of the document.
        GoToHeading,
        /// Shows the next document.
        NextTab,
        /// Shows the previous document.
        PreviousTab,
        /// Shows the next finding of the review.
        NextFinding,
        /// Shows the previous finding of the review.
        PreviousFinding,
        /// Replaces the text of the open finding.
        ApplyFinding,
        /// Keeps the text of the open finding.
        KeepFinding,
        /// Moves the selection to the next row, or to the next choice.
        SelectNext,
        /// Moves the selection to the previous row, or to the previous choice.
        SelectPrevious,
        /// Opens the folder of the selected row.
        ExpandRow,
        /// Closes the folder of the selected row.
        CollapseRow,
        /// Performs the main command of the selected row.
        Confirm,
        /// Moves the selected row to the Trash.
        Remove,
    ]
);

/// Registers the commands that work without a window, the keys, and the menus.
pub fn init(cx: &mut App) {
    stet_editor::init(cx);
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenWebsite, cx| cx.open_url(WEBSITE));

    let window = Some(WINDOW_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-,", ShowSettings, window),
        KeyBinding::new("cmd-n", NewDocument, window),
        KeyBinding::new("cmd-o", OpenFile, window),
        KeyBinding::new("alt-cmd-o", OpenFolder, window),
        KeyBinding::new("cmd-s", Save, window),
        KeyBinding::new("shift-cmd-s", SaveAs, window),
        KeyBinding::new("alt-cmd-r", ShowInFinder, window),
        KeyBinding::new("shift-cmd-e", ExportHtml, window),
        // Command-P opens a document, as in other editors.
        KeyBinding::new("alt-cmd-p", Print, window),
        KeyBinding::new("alt-cmd-c", CopyHtml, window),
        KeyBinding::new("cmd-w", CloseTab, window),
        KeyBinding::new("shift-cmd-w", CloseWindow, window),
        KeyBinding::new("cmd-m", Minimize, window),
        KeyBinding::new("cmd-f", Find, window),
        KeyBinding::new("alt-cmd-f", FindAndReplace, window),
        KeyBinding::new("cmd-g", FindNext, window),
        KeyBinding::new("shift-cmd-g", FindPrevious, window),
        KeyBinding::new("cmd-r", Refresh, window),
        KeyBinding::new("cmd-1", ShowFiles, window),
        KeyBinding::new("cmd-2", ShowSearch, window),
        KeyBinding::new("shift-cmd-f", ShowSearch, window),
        KeyBinding::new("cmd-3", ShowProblems, window),
        KeyBinding::new("cmd-4", ShowOutline, window),
        KeyBinding::new("cmd-5", ShowLinks, window),
        KeyBinding::new("cmd-6", ShowFindings, window),
        KeyBinding::new("ctrl-cmd-s", ToggleSidebar, window),
        KeyBinding::new("alt-cmd-0", TogglePanel, window),
        KeyBinding::new("shift-cmd-r", ToggleReview, window),
        KeyBinding::new("shift-cmd-d", ToggleFocusMode, window),
        KeyBinding::new("cmd-=", LargerText, window),
        // The key that types a plus sign needs Shift on most keyboards.
        KeyBinding::new("cmd-+", LargerText, window),
        KeyBinding::new("cmd--", SmallerText, window),
        KeyBinding::new("cmd-0", ResetTextSize, window),
        KeyBinding::new("cmd-k", ShowCommands, window),
        KeyBinding::new("cmd-p", GoToFile, window),
        KeyBinding::new("shift-cmd-o", GoToHeading, window),
        KeyBinding::new("ctrl-tab", NextTab, window),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, window),
        KeyBinding::new("shift-cmd-]", NextTab, window),
        KeyBinding::new("shift-cmd-[", PreviousTab, window),
        KeyBinding::new("cmd-;", NextFinding, window),
        KeyBinding::new("shift-cmd-;", PreviousFinding, window),
        KeyBinding::new("cmd-enter", ApplyFinding, window),
        KeyBinding::new("alt-cmd-enter", KeepFinding, window),
        KeyBinding::new("escape", Dismiss, Some(FIND_CONTEXT)),
        KeyBinding::new("escape", Dismiss, window),
        // The editor has the same keys, but the focus can be in the margin or in a list.
        KeyBinding::new("cmd-z", Run(Command::Undo), window),
        KeyBinding::new("shift-cmd-z", Run(Command::Redo), window),
    ]);
    let list = Some(LIST_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, list),
        KeyBinding::new("up", SelectPrevious, list),
        KeyBinding::new("right", ExpandRow, list),
        KeyBinding::new("left", CollapseRow, list),
        KeyBinding::new("enter", Confirm, list),
        KeyBinding::new("space", Confirm, list),
        KeyBinding::new("cmd-backspace", Remove, list),
    ]);
    let choice = Some(CHOICE_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("right", SelectNext, choice),
        KeyBinding::new("down", SelectNext, choice),
        KeyBinding::new("left", SelectPrevious, choice),
        KeyBinding::new("up", SelectPrevious, choice),
    ]);
    cx.set_menus(menus());
}

/// Returns a click handler that runs `action`. Buttons, menus, and keys
/// therefore share one implementation.
pub fn dispatch(
    action: impl Action + Clone,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx)
}

fn menus() -> Vec<Menu> {
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu::new(name).items(items);
    vec![
        menu(
            "Stet",
            vec![
                MenuItem::action("About Stet", About),
                MenuItem::separator(),
                MenuItem::action("Settings…", ShowSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Hide Stet", Hide),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::action("Show All", ShowAll),
                MenuItem::separator(),
                MenuItem::action("Quit Stet", Quit),
            ],
        ),
        menu(
            "File",
            vec![
                MenuItem::action("New Document", NewDocument),
                MenuItem::action("Open File…", OpenFile),
                MenuItem::action("Open Folder…", OpenFolder),
                MenuItem::action("Switch Folder…", SwitchFolder),
                MenuItem::separator(),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As…", SaveAs),
                MenuItem::action("Rename…", Rename),
                MenuItem::action("Show in Finder", ShowInFinder),
                MenuItem::action("Convert to UTF-8", ConvertToUtf8),
                MenuItem::separator(),
                MenuItem::action("Export as HTML…", ExportHtml),
                MenuItem::action("Export as PDF…", ExportPdf),
                MenuItem::action("Copy as HTML", CopyHtml),
                MenuItem::action("Copy as Plain Text", CopyPlainText),
                MenuItem::separator(),
                MenuItem::action("Print…", Print),
                MenuItem::separator(),
                MenuItem::action("Close Document", CloseTab),
                MenuItem::action("Close Window", CloseWindow),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
                MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
                MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
                MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
                MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action("Find", Find),
                MenuItem::action("Find and Replace…", FindAndReplace),
                MenuItem::action("Find Next", FindNext),
                MenuItem::action("Find Previous", FindPrevious),
                MenuItem::action("Search in Folder", ShowSearch),
                MenuItem::separator(),
                MenuItem::action("Undo Changes of Files", UndoFileChanges),
            ],
        ),
        menu("Format", format_items()),
        menu(
            "Review",
            vec![
                MenuItem::action("Next Finding", NextFinding),
                MenuItem::action("Previous Finding", PreviousFinding),
                MenuItem::separator(),
                MenuItem::action("Apply", ApplyFinding),
                MenuItem::action("Stet", KeepFinding),
                MenuItem::separator(),
                MenuItem::action("Show or Hide Marks", ToggleReview),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Files", ShowFiles),
                MenuItem::action("Search", ShowSearch),
                MenuItem::action("Problems", ShowProblems),
                MenuItem::action("Outline", ShowOutline),
                MenuItem::action("Links", ShowLinks),
                MenuItem::action("Findings", ShowFindings),
                MenuItem::separator(),
                MenuItem::action("Show or Hide Sidebar", ToggleSidebar),
                MenuItem::action("Show or Hide Panel", TogglePanel),
                MenuItem::action("Focus Mode", ToggleFocusMode),
                MenuItem::separator(),
                MenuItem::action("Larger Text", LargerText),
                MenuItem::action("Smaller Text", SmallerText),
                MenuItem::action("Original Text Size", ResetTextSize),
                MenuItem::separator(),
                MenuItem::action("Refresh", Refresh),
                MenuItem::action("All Commands…", ShowCommands),
            ],
        ),
        menu(
            "Go",
            vec![
                MenuItem::action("File…", GoToFile),
                MenuItem::action("Heading…", GoToHeading),
                MenuItem::separator(),
                MenuItem::action("Next Document", NextTab),
                MenuItem::action("Previous Document", PreviousTab),
            ],
        ),
        menu(
            "Window",
            vec![
                MenuItem::action("Minimize", Minimize),
                MenuItem::action("Zoom", Zoom),
            ],
        ),
        menu(
            "Help",
            vec![MenuItem::action("Stet on GitHub", OpenWebsite)],
        ),
    ]
}

fn format_items() -> Vec<MenuItem> {
    let item = |name: &'static str, command| MenuItem::action(name, Run(command));
    let heading = |name, level| item(name, Command::Heading(Some(level)));
    vec![
        item("Bold", Command::Format(InlineFormat::Strong)),
        item("Italic", Command::Format(InlineFormat::Emphasis)),
        item("Code", Command::Format(InlineFormat::Code)),
        item(
            "Strikethrough",
            Command::Format(InlineFormat::Strikethrough),
        ),
        item("Link", Command::Link),
        MenuItem::separator(),
        heading("Heading 1", 1),
        heading("Heading 2", 2),
        heading("Heading 3", 3),
        heading("Heading 4", 4),
        heading("Heading 5", 5),
        heading("Heading 6", 6),
        item("Body Text", Command::Heading(None)),
        MenuItem::separator(),
        item("Task", Command::Task),
        item("Indent", Command::Indent),
        item("Outdent", Command::Outdent),
        MenuItem::separator(),
        item("Insert Row Above", Command::Row(Side::Before)),
        item("Insert Row Below", Command::Row(Side::After)),
        item("Insert Column Before", Command::Column(Side::Before)),
        item("Insert Column After", Command::Column(Side::After)),
        item("Delete Row", Command::DeleteRow),
        item("Delete Column", Command::DeleteColumn),
        item("Align Table Columns", Command::AlignTable),
    ]
}

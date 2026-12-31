//! Files, folders, and the clipboard.

use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeHTML, NSPasteboardTypeString, NSWorkspace};
use objc2_foundation::{NSArray, NSFileManager, NSString, NSURL};

/// Selects a file or a folder in the Finder.
pub fn reveal_in_finder(file: &Path) {
    NSWorkspace::sharedWorkspace()
        .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[file_url(file)]));
}

/// Moves a file or a folder to the Trash.
///
/// # Errors
///
/// Returns the explanation of macOS when the volume has no Trash, or when the user
/// may not move the file.
pub fn move_to_trash(file: &Path) -> Result<(), String> {
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&file_url(file), None)
        .map_err(|error| error.localizedDescription().to_string())
}

/// Returns the path of a URL that starts with `file:`.
pub fn file_from_url(url: &str) -> Option<PathBuf> {
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    let path = url.isFileURL().then(|| url.path())??;
    Some(PathBuf::from(path.to_string()))
}

/// Copies a formatted text. An application without formats receives `text`.
pub fn copy_html(html: &str, text: &str) {
    write_html(&NSPasteboard::generalPasteboard(), html, text);
}

fn write_html(pasteboard: &NSPasteboard, html: &str, text: &str) {
    pasteboard.clearContents();
    // SAFETY: AppKit defines both constants.
    let types = unsafe { [(NSPasteboardTypeHTML, html), (NSPasteboardTypeString, text)] };
    for (kind, content) in types {
        if !pasteboard.setString_forType(&NSString::from_str(content), kind) {
            log::warn!("Cannot copy the text as {kind}");
        }
    }
}

pub(crate) fn file_url(file: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_url_becomes_a_path() {
        assert_eq!(
            file_from_url("file:///Users/me/My%20guide.md"),
            Some(PathBuf::from("/Users/me/My guide.md"))
        );
        assert_eq!(file_from_url("https://example.com/guide.md"), None);
    }

    #[test]
    fn a_missing_file_does_not_move_to_the_trash() {
        assert!(move_to_trash(Path::new("/missing/guide.md")).is_err());
    }

    #[test]
    fn the_clipboard_has_both_forms() {
        // A pasteboard of its own keeps the clipboard of the user.
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        write_html(&pasteboard, "<b>値</b>", "値");
        // SAFETY: AppKit defines both constants.
        let types = unsafe { [NSPasteboardTypeHTML, NSPasteboardTypeString] };
        let read = types.map(|kind| pasteboard.stringForType(kind).map(|text| text.to_string()));
        assert_eq!(read, [Some("<b>値</b>".into()), Some("値".into())]);
        pasteboard.clearContents();
    }
}

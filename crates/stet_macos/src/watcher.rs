//! Reports changes of files.

use std::path::{Path, PathBuf};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

/// Reports the changed files of some folders until the value is dropped.
#[derive(Debug)]
pub struct FolderWatcher {
    watcher: RecommendedWatcher,
}

impl FolderWatcher {
    /// Calls `on_change` from another thread with the changed files.
    ///
    /// # Errors
    ///
    /// Returns an error if macOS cannot start the watcher.
    pub fn new(on_change: impl Fn(Vec<PathBuf>) + Send + 'static) -> Result<Self, notify::Error> {
        let watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
                Ok(event) if matches!(event.kind, EventKind::Access(_)) => {}
                Ok(event) => on_change(event.paths),
                Err(error) => log::warn!("Cannot read the changes of files: {error}"),
            })?;
        Ok(Self { watcher })
    }

    /// Also reports the changes in a folder. With `includes_subfolders`, the reports
    /// contain the files in all folders below it.
    ///
    /// # Errors
    ///
    /// Returns an error if the folder does not exist.
    pub fn watch(&mut self, folder: &Path, includes_subfolders: bool) -> Result<(), notify::Error> {
        let mode = if includes_subfolders {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        self.watcher.watch(folder, mode)
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::mpsc, time::Duration};

    use super::*;

    /// macOS reports a change with a delay.
    const TIMEOUT: Duration = Duration::from_secs(10);

    #[test]
    fn reports_a_new_file_in_a_subfolder() {
        let folder = tempfile::tempdir().unwrap();
        // The path of a temporary folder contains a link.
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir(root.join("docs")).unwrap();
        let (sender, changes) = mpsc::channel();
        let mut watcher = FolderWatcher::new(move |paths| drop(sender.send(paths))).unwrap();
        watcher.watch(&root, true).unwrap();
        let file = root.join("docs/guide.md");
        fs::write(&file, "# Guide").unwrap();
        loop {
            let paths = changes.recv_timeout(TIMEOUT).expect("no change reported");
            if paths.contains(&file) {
                break;
            }
        }
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let mut watcher = FolderWatcher::new(|_| {}).unwrap();
        assert!(watcher.watch(&folder.path().join("missing"), true).is_err());
    }
}

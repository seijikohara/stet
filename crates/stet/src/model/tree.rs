//! The rows of the tree with the files of a folder.

use std::{collections::HashSet, path::Path, sync::Arc};

use stet_core::library::{FileKind, Index};

/// A visible file or folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: Arc<Path>,
    /// The number of folders around the row.
    pub depth: usize,
    pub kind: RowKind,
}

/// The kind of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Folder { is_open: bool },
    Document,
    Image,
}

/// Returns the rows in the order of the tree. The folders come before the files. The
/// tree leaves out the folders without a document and without an image.
pub fn rows(index: &Index, closed: &HashSet<Arc<Path>>) -> Vec<Row> {
    let files: Vec<(Arc<Path>, RowKind)> = index
        .files()
        .iter()
        .filter_map(|file| {
            let kind = match file.kind {
                FileKind::Markdown => RowKind::Document,
                FileKind::Image => RowKind::Image,
                FileKind::Other => return None,
            };
            Some((Arc::clone(&file.path), kind))
        })
        .collect();
    let mut rows = Vec::new();
    add(&mut rows, index.root(), &files, 0, closed);
    rows
}

/// Adds the content of a folder. `files` contains all files below it.
fn add(
    rows: &mut Vec<Row>,
    folder: &Path,
    files: &[(Arc<Path>, RowKind)],
    depth: usize,
    closed: &HashSet<Arc<Path>>,
) {
    // The files of a folder are next to each other, because the index is in order.
    let child = |path: &Path| {
        let below = path.strip_prefix(folder).unwrap_or(path);
        below.components().next().map(|name| folder.join(name))
    };
    let mut documents = Vec::new();
    let mut folders = Vec::new();
    for group in files.chunk_by(|(first, _), (second, _)| child(first) == child(second)) {
        let Some(path) = child(&group[0].0) else {
            continue;
        };
        if *path == *group[0].0 {
            documents.push(&group[0]);
        } else {
            folders.push((Arc::<Path>::from(path), group));
        }
    }
    let key = |path: &Path| path.to_string_lossy().to_lowercase();
    folders.sort_by_cached_key(|(path, _)| key(path));
    documents.sort_by_cached_key(|(path, _)| key(path));
    for (path, group) in folders {
        let is_open = !closed.contains(&path);
        rows.push(Row {
            path: Arc::clone(&path),
            depth,
            kind: RowKind::Folder { is_open },
        });
        if is_open {
            add(rows, &path, group, depth + 1, closed);
        }
    }
    rows.extend(documents.into_iter().map(|(path, kind)| Row {
        path: Arc::clone(path),
        depth,
        kind: *kind,
    }));
}

#[cfg(test)]
mod tests {
    use std::fs;

    use stet_core::{Control, library::Library};

    use super::*;

    #[test]
    fn the_folders_come_first() {
        let folder = tempfile::tempdir().unwrap();
        for name in [
            "zebra.md",
            "Apple.md",
            "guide/start.md",
            "guide/img/a.png",
            "guide-old.md",
            "src/main.rs",
        ] {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let library = Library::open(folder.path(), &Control::default()).unwrap();
        let index = library.index();
        let texts = |closed: &HashSet<Arc<Path>>| -> Vec<String> {
            rows(&index, closed)
                .iter()
                .map(|row| {
                    let name = crate::format::name(&row.path);
                    let is_folder = matches!(row.kind, RowKind::Folder { .. });
                    let sign = if is_folder { "/" } else { "" };
                    format!("{}{name}{sign}", "  ".repeat(row.depth))
                })
                .collect()
        };
        assert_eq!(
            texts(&HashSet::new()),
            [
                "guide/",
                "  img/",
                "    a.png",
                "  start.md",
                "Apple.md",
                "guide-old.md",
                "zebra.md",
            ]
        );
        let closed = HashSet::from([Arc::from(index.root().join("guide"))]);
        assert_eq!(
            texts(&closed),
            ["guide/", "Apple.md", "guide-old.md", "zebra.md"]
        );
    }
}

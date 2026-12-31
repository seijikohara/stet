//! The replacement of text in all pages.

use std::{collections::HashMap, path::Path, sync::Arc};

use super::{Excerpt, FileChange, Index, Pattern, SearchQuery, change::new_ranges, excerpt};
use crate::{
    Control, Error,
    document::{Contents, Document, Edit, Replacement, Selection},
    parallel,
};

/// The replacements in one page, which the user can check before the change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileReplacement {
    /// The file.
    pub path: Arc<Path>,
    /// The new texts, in the order of the text. There is at least one.
    pub replacements: Vec<Replacement>,
    /// The lines after the change. The matches are the new texts.
    pub excerpts: Vec<Excerpt>,
    /// The text that the ranges refer to.
    text: String,
}

impl Index {
    /// Returns the replacements of all matches of a query with `template`, which has the
    /// syntax of [`Pattern::replace`]. The function does not change the disk.
    ///
    /// `unsaved` has the text of the open documents that differs from the disk. A match
    /// that is equal to its new text needs no replacement.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPattern`] for an invalid regular expression, and
    /// [`Error::Canceled`] after a cancellation.
    pub fn replace(
        &self,
        query: &SearchQuery,
        template: &str,
        unsaved: &HashMap<Arc<Path>, String>,
        control: &Control,
    ) -> Result<Vec<FileReplacement>, Error> {
        let pattern = Pattern::new(query)?;
        let files = parallel::map(&self.pages(), control, |(path, page)| {
            let text = unsaved.get(*path).unwrap_or(&page.text);
            let matches: Vec<_> = pattern
                .matches(text)
                .take_while(|_| !control.is_canceled())
                .collect();
            let edit = pattern.replace(text, &matches, template, Selection::default());
            let mut replacements = edit.replacements;
            replacements.retain(|new| text[new.range.clone()] != new.text);
            if replacements.is_empty() {
                return None;
            }
            let after = replaced(text, &replacements);
            let ranges: Vec<_> = new_ranges(&replacements).collect();
            Some(FileReplacement {
                path: Arc::clone(path),
                excerpts: excerpt::excerpts(&after, &ranges),
                replacements,
                text: text.clone(),
            })
        })?;
        Ok(files.into_iter().flatten().collect())
    }
}

impl FileReplacement {
    /// Changes the file on the disk.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChangedOnDisk`] when the text of the file differs from the text of
    /// the search, and the errors of [`FileChange::apply`].
    pub fn apply(&self) -> Result<FileChange, Error> {
        let old = Contents::read(&self.path)?;
        if old.text() != self.text {
            return Err(Error::ChangedOnDisk(self.path.to_path_buf()));
        }
        let change = FileChange::new(self.path.to_path_buf(), old, &self.replacements);
        change.apply()?;
        Ok(change)
    }

    /// Returns the edit for an open document, and its change. The result is `None` when
    /// the document changed after the search.
    pub fn edit(&self, document: &Document) -> Option<(Edit, FileChange)> {
        (document.text() == self.text).then(|| {
            let edit = Edit {
                selection: document.selection().after(&self.replacements),
                replacements: self.replacements.clone(),
            };
            let path = self.path.to_path_buf();
            let change = FileChange::new(path, document.contents(), &self.replacements);
            (edit, change)
        })
    }
}

fn replaced(text: &str, replacements: &[Replacement]) -> String {
    let mut result = String::with_capacity(text.len());
    let mut position = 0;
    for replacement in replacements {
        result.push_str(&text[position..replacement.range.start]);
        result.push_str(&replacement.text);
        position = replacement.range.end;
    }
    result + &text[position..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::Folder;

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_owned(),
            ..SearchQuery::default()
        }
    }

    fn plan(folder: &Folder, query: &SearchQuery, template: &str) -> Vec<FileReplacement> {
        let index = folder.open().index();
        let (unsaved, control) = (HashMap::new(), Control::default());
        index.replace(query, template, &unsaved, &control).unwrap()
    }

    #[test]
    fn shows_the_lines_after_the_change() {
        let folder = Folder::new(&[
            ("a.md", "A job and a job.\r\n\r\nNo.\r\nJob\r\n"),
            ("b.md", "Nothing."),
            ("c.md", "job"),
        ]);
        let files = plan(&folder, &query("job"), "task");
        let shown: Vec<_> = files
            .iter()
            .map(|file| {
                let lines = file.excerpts.iter();
                let lines: Vec<_> = lines.map(|line| (line.line, line.text.as_str())).collect();
                (file.replacements.len(), lines)
            })
            .collect();
        assert_eq!(
            shown,
            [
                (3, vec![(1, "A task and a task."), (4, "task")]),
                (1, vec![(1, "task")])
            ]
        );
        assert_eq!(&files[0].excerpts[0].matches[1], &(13..17));
        // The preview changes nothing.
        assert_eq!(folder.read("c.md"), "job");
        for file in &files {
            file.apply().unwrap();
        }
        assert_eq!(
            folder.read("a.md"),
            "A task and a task.\r\n\r\nNo.\r\ntask\r\n"
        );
    }

    #[test]
    fn a_replacement_uses_the_groups_and_skips_equal_text() {
        let folder = Folder::new(&[("a.md", "v1 v2"), ("b.md", "Job")]);
        let regex = SearchQuery {
            is_regex: true,
            ..query(r"v(\d)")
        };
        let files = plan(&folder, &regex, "$1.0");
        assert_eq!(files[0].excerpts[0].text, "1.0 2.0");
        assert_eq!(plan(&folder, &query("job"), "Job"), []);
        let removed = plan(&folder, &query("job"), "");
        assert_eq!(removed[0].excerpts[0].text, "");
        assert_eq!(plan(&folder, &query(""), "x"), []);
    }

    #[test]
    fn a_change_after_the_search_stays() {
        let folder = Folder::new(&[("a.md", "job")]);
        let files = plan(&folder, &query("job"), "task");
        folder.write("a.md", "a job");
        assert!(matches!(files[0].apply(), Err(Error::ChangedOnDisk(_))));
        assert_eq!(folder.read("a.md"), "a job");
    }

    #[test]
    fn an_open_document_uses_its_own_text() {
        let folder = Folder::new(&[("a.md", "job")]);
        let index = folder.open().index();
        let path = Arc::clone(&index.files()[0].path);
        let unsaved = HashMap::from([(path, "job\njob".to_owned())]);
        let files = index
            .replace(&query("job"), "task", &unsaved, &Control::default())
            .unwrap();
        assert_eq!(files[0].replacements.len(), 2);
        let mut document = Document::new(Contents::from_bytes(b"job\njob".to_vec()).unwrap());
        let (edit, change) = files[0].edit(&document).unwrap();
        document.apply(&edit);
        assert_eq!(document.text(), "task\ntask");
        assert!(files[0].edit(&document).is_none());
        document.apply(&change.undo_edit(&document).unwrap());
        assert_eq!(document.text(), "job\njob");
        assert_eq!(folder.read("a.md"), "job");
    }

    #[test]
    fn reports_a_wrong_expression_and_a_cancellation() {
        let folder = Folder::new(&[("a.md", "job")]);
        let index = folder.open().index();
        let regex = SearchQuery {
            is_regex: true,
            ..query("(")
        };
        let control = Control::default();
        let result = index.replace(&regex, "", &HashMap::new(), &control);
        assert!(matches!(result, Err(Error::InvalidPattern(_))));
        control.cancel();
        let result = index.replace(&query("job"), "", &HashMap::new(), &control);
        assert!(matches!(result, Err(Error::Canceled)));
    }
}

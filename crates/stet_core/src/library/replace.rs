//! The replacement of text in all pages.

use std::{collections::HashMap, path::Path, sync::Arc};

use super::{
    Excerpt, FileChange, Index, SearchQuery, change::new_ranges, excerpt, search::Patterns,
};
use crate::{
    Control, Error,
    document::{Contents, Document, Edit, Encoding, KnownEncoding, Replacement, Selection},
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
    /// The encoding of the text. The new texts have only its signs.
    encoding: Encoding,
    known: Option<KnownEncoding>,
}

impl Index {
    /// Returns the replacements of all matches of a query with `template`, which has the
    /// syntax of [`Pattern::replace`](super::Pattern::replace). The function does not change the disk.
    ///
    /// `unsaved` has the open documents whose contents differ from the disk. A match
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
        unsaved: &HashMap<Arc<Path>, Contents>,
        control: &Control,
    ) -> Result<Vec<FileReplacement>, Error> {
        let patterns = Patterns::new(query)?;
        let files = parallel::map(&self.files_with_pages(), control, |(file, page)| {
            let unsaved = unsaved.get(&file.path);
            let (text, encoding) = unsaved.map_or_else(
                || (page.text.as_str(), file.encoding),
                |contents| (contents.text(), contents.format.encoding),
            );
            let pattern = patterns.get(encoding);
            let matches: Vec<_> = pattern
                .matches(text)
                .take_while(|_| !control.is_canceled())
                .collect();
            let edit = pattern.replace(text, &matches, template, Selection::default());
            let mut replacements = edit.adapted(encoding).into_owned().replacements;
            replacements.retain(|new| text[new.range.clone()] != new.text);
            if replacements.is_empty() {
                return None;
            }
            let after = replaced(text, &replacements);
            let ranges: Vec<_> = new_ranges(&replacements).collect();
            let known = match unsaved {
                // The application can save the document before the replacement. A document that
                // it cannot save changes only in its editor.
                Some(contents) => contents.known_encoding(&file.path).ok(),
                None => file.known.clone(),
            };
            Some(FileReplacement {
                path: Arc::clone(&file.path),
                excerpts: excerpt::excerpts(&after, &ranges),
                replacements,
                text: text.to_owned(),
                encoding,
                known,
            })
        })?;
        Ok(files.into_iter().flatten().collect())
    }

    /// Returns the files that can contain a match, but whose bytes do not decide their
    /// encoding. [`Index::replace`] ignores the files, because a new text in the wrong
    /// encoding damages them.
    ///
    /// # Errors
    ///
    /// The errors are the same as for [`Index::replace`].
    pub fn uncertain_matches(
        &self,
        query: &SearchQuery,
        control: &Control,
    ) -> Result<Vec<Arc<Path>>, Error> {
        let patterns = Patterns::new(query)?;
        let files = parallel::map(self.problems(), control, |problem| {
            let has_match = |encoding: &Encoding| {
                let pattern = patterns.get(*encoding);
                Contents::read_as(&problem.path, Some(*encoding))
                    .is_ok_and(|contents| pattern.matches(contents.text()).next().is_some())
            };
            let is_found = problem.encodings.iter().any(has_match);
            is_found.then(|| Arc::clone(&problem.path))
        })?;
        Ok(files.into_iter().flatten().collect())
    }
}

impl FileReplacement {
    /// Changes the file on the disk. `latest` is the current entry of
    /// [`Encodings`](super::Encodings) for the file, which can be newer than the search.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChangedOnDisk`] when the text or the encoding of the file differs
    /// from the one of the search, and the errors of [`FileChange::apply`].
    pub fn apply(&self, latest: Option<&KnownEncoding>) -> Result<FileChange, Error> {
        let change = FileChange::of_file(
            &self.path,
            &self.text,
            self.encoding,
            self.known.as_ref(),
            latest,
            &self.replacements,
        )?;
        change.apply()?;
        Ok(change)
    }

    /// Returns the edit for an open document, and its change. The result is `None` when
    /// the document changed after the search.
    pub fn edit(&self, document: &Document) -> Option<(Edit, FileChange)> {
        let is_same = document.text() == self.text && document.format().encoding == self.encoding;
        is_same.then(|| {
            let edit = Edit {
                replacements: self.replacements.clone(),
                selection: document.selection().after(&self.replacements),
            };
            let path = self.path.to_path_buf();
            let change = FileChange::new(path, document.contents(), &edit.replacements);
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
    use std::fs;

    use super::*;
    use crate::{document::Format, library::testing::Folder};

    fn encoded(text: &str, encoding: Encoding) -> Vec<u8> {
        let format = Format {
            encoding,
            ..Format::default()
        };
        Contents::new(text, format).to_bytes().unwrap()
    }

    fn shift_jis(text: &str) -> Vec<u8> {
        encoded(text, Encoding::ShiftJis)
    }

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
            file.apply(None).unwrap();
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
        assert!(matches!(files[0].apply(None), Err(Error::ChangedOnDisk(_))));
        assert_eq!(folder.read("a.md"), "a job");
    }

    #[test]
    fn an_open_document_uses_its_own_text() {
        let folder = Folder::new(&[("a.md", "job")]);
        let index = folder.open().index();
        let path = Arc::clone(&index.files()[0].path);
        let contents = Contents::new("job\njob", Format::default());
        let unsaved = HashMap::from([(path, contents)]);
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
    fn a_file_with_two_possible_encodings_stays() {
        let folder = Folder::new(&[("a.md", "job")]);
        for (name, text) in [("b.md", "job ｶﾀｶﾅ､ｶﾀｶﾅ｡"), ("c.md", "no match ｱｲｳｴ")]
        {
            fs::write(folder.path(name), shift_jis(text)).unwrap();
        }
        // The bytes decide the encoding of the file.
        fs::write(folder.path("d.md"), shift_jis("job です")).unwrap();
        let files = plan(&folder, &query("job"), "作業");
        let names: Vec<_> = files.iter().map(|file| file.path.file_name()).collect();
        assert_eq!(names, [Some("a.md".as_ref()), Some("d.md".as_ref())]);
        let index = folder.open().index();
        let uncertain = |text: &str| {
            let found = index.uncertain_matches(&query(text), &Control::default());
            found.unwrap()
        };
        assert_eq!(uncertain("job"), [Arc::from(folder.path("b.md"))]);
        assert_eq!(uncertain("ｶﾀｶﾅ"), [Arc::from(folder.path("b.md"))]);
        assert_eq!(uncertain("no job"), []);
    }

    #[test]
    fn names_a_file_that_only_its_earlier_encoding_makes_uncertain() {
        let folder = Folder::new(&[("a.md", "¾ job")]);
        let library = folder.open_as("a.md", Encoding::EucJp);
        // The bytes are `他 job x` in EUC-JP. Without the earlier encoding, they are UTF-8.
        folder.write("a.md", "¾ job x");
        assert!(folder.update(&library, &["a.md"]));
        let index = library.index();
        let (unsaved, control) = (HashMap::new(), Control::default());
        let files = index.replace(&query("job"), "作業", &unsaved, &control);
        assert_eq!(files.unwrap(), []);
        for (text, is_found) in [("job", true), ("他", true), ("¾", true), ("店", false)] {
            let found = index.uncertain_matches(&query(text), &control).unwrap();
            assert_eq!(!found.is_empty(), is_found, "{text}");
        }
    }

    #[test]
    fn a_file_that_becomes_uncertain_after_the_search_stays() {
        let folder = Folder::new(&[("a.md", "job")]);
        let files = plan(&folder, &query("job"), "作業");
        let bytes = shift_jis("job ｶﾀｶﾅ､ｶﾀｶﾅ｡");
        fs::write(folder.path("a.md"), &bytes).unwrap();
        assert!(matches!(
            files[0].apply(None),
            Err(Error::UncertainEncoding(_))
        ));
        assert_eq!(fs::read(folder.path("a.md")).unwrap(), bytes);
    }

    #[test]
    fn a_new_text_gets_the_selected_encoding() {
        // The bytes are `他 job` in EUC-JP, and `¾ job` in UTF-8.
        const JOB: &[u8] = b"\xC2\xBE job";
        const TASK: &[u8] = b"\xC2\xBE \xBA\xEE\xB6\xC8";
        let folder = Folder::new(&[("a.md", "")]);
        let path = folder.path("a.md");
        fs::write(&path, JOB).unwrap();
        let index = folder.open_as("a.md", Encoding::EucJp).index();
        let (unsaved, control) = (HashMap::new(), Control::default());
        let files = index.replace(&query("job"), "作業", &unsaved, &control);
        let file = files.unwrap().remove(0);
        assert_eq!(file.excerpts[0].text, "他 作業");
        let change = file.apply(None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), TASK);
        change.undo().unwrap();
        assert_eq!(fs::read(&path).unwrap(), JOB);
        // Another application saves the same text in UTF-8.
        folder.write("a.md", "他 job");
        assert!(matches!(file.apply(None), Err(Error::ChangedOnDisk(_))));
        assert_eq!(folder.read("a.md"), "他 job");
        let mut document = Document::new(Contents::new("他 job", Format::default()));
        assert!(file.edit(&document).is_none());
        document = Document::new(Contents::read_as(&path, Some(Encoding::EucJp)).unwrap());
        assert_eq!(document.format().encoding, Encoding::Utf8);
        assert!(file.edit(&document).is_none());
    }

    #[test]
    fn an_encoding_that_is_newer_than_the_search_stops_the_replacement() {
        // The bytes are `他 job` in EUC-JP.
        const JOB: &str = "¾ job";
        let folder = Folder::new(&[("a.md", JOB)]);
        let path = folder.path("a.md");
        let files = plan(&folder, &query("job"), "作業");
        let known = |encoding| KnownEncoding::new(encoding, JOB.as_bytes());
        let result = files[0].apply(Some(&known(Encoding::EucJp)));
        assert!(matches!(result, Err(Error::ChangedOnDisk(_))));
        // The encoding of older bytes does not decide.
        let older = KnownEncoding::new(Encoding::EucJp, b"job");
        let result = files[0].apply(Some(&older));
        assert!(matches!(result, Err(Error::UncertainEncoding(_))));
        assert_eq!(folder.read("a.md"), JOB);
        files[0].apply(Some(&known(Encoding::Utf8))).unwrap();
        assert_eq!(folder.read("a.md"), "¾ 作業");

        folder.write("a.md", JOB);
        let index = folder.open_as("a.md", Encoding::EucJp).index();
        let (unsaved, control) = (HashMap::new(), Control::default());
        let files = index.replace(&query("job"), "作業", &unsaved, &control);
        let files = files.unwrap();
        let result = files[0].apply(Some(&known(Encoding::Utf8)));
        assert!(matches!(result, Err(Error::ChangedOnDisk(_))));
        files[0].apply(Some(&known(Encoding::EucJp))).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"\xC2\xBE \xBA\xEE\xB6\xC8");
    }

    #[test]
    fn a_save_after_the_search_keeps_the_selected_encoding() {
        let folder = Folder::new(&[("a.md", "")]);
        let path = folder.path("a.md");
        let index = folder.open().index();
        // The bytes are also valid in EUC-JP.
        let mut contents = Contents::new("job ｶﾀｶﾅ､ｶﾀｶﾅ｡", Format::default());
        contents.format.encoding = Encoding::ShiftJis;
        let unsaved = HashMap::from([(Arc::from(path.as_path()), contents.clone())]);
        let files = index.replace(&query("job"), "作業", &unsaved, &Control::default());
        contents.write(&path, None).unwrap();
        files.unwrap()[0].apply(None).unwrap();
        let expected = shift_jis("作業 ｶﾀｶﾅ､ｶﾀｶﾅ｡");
        assert_eq!(fs::read(&path).unwrap(), expected);
    }

    #[test]
    fn a_new_text_gets_the_form_of_the_encoding() {
        let folder = Folder::new(&[("a.md", "job です"), ("b.md", "")]);
        let bytes = shift_jis("job です");
        fs::write(folder.path("b.md"), &bytes).unwrap();
        let files = plan(&folder, &query("job"), "1¢〜2¢");
        let change = files[0].apply(None).unwrap();
        assert_eq!(folder.read("a.md"), "1¢〜2¢ です");
        change.undo().unwrap();
        let change = files[1].apply(None).unwrap();
        let changed = shift_jis("1￠～2￠ です");
        assert_eq!(fs::read(folder.path("b.md")).unwrap(), changed);
        change.undo().unwrap();
        assert_eq!(fs::read(folder.path("b.md")).unwrap(), bytes);

        let mut document = Document::new(Contents::from_bytes(bytes).unwrap());
        let (edit, change) = files[1].edit(&document).unwrap();
        document.apply(&edit);
        assert_eq!(document.contents().to_bytes().unwrap(), changed);
        document.apply(&change.undo_edit(&document).unwrap());
        assert_eq!(document.text(), "job です");
    }

    #[test]
    fn a_query_gets_the_form_of_the_encoding() {
        let folder = Folder::new(&[("a.md", "9〜17"), ("b.md", "9～17"), ("c.md", "")]);
        let c = folder.path("c.md");
        fs::write(&c, shift_jis("9～17、です")).unwrap();
        // The bytes of the file have two meanings.
        let d = folder.path("d.md");
        fs::write(&d, shift_jis("9～17 ｶﾀｶﾅ")).unwrap();
        let index = folder.open().index();
        let control = Control::default();
        let regex = SearchQuery {
            is_regex: true,
            ..query(r"(\d)〜(\d+)")
        };
        for query in [query("9〜17"), regex] {
            let found = index.search(&query, 10, &control).unwrap().files;
            let paths: Vec<_> = found.iter().map(|file| &*file.path).collect();
            assert_eq!(paths, [folder.path("a.md"), c.clone()]);
            let uncertain = index.uncertain_matches(&query, &control).unwrap();
            assert_eq!(uncertain, [Arc::from(d.as_path())]);
        }
        let files = plan(&folder, &query("9〜17"), "8〜16");
        assert_eq!(files[1].excerpts[0].text, "8～16、です");
        files[1].apply(None).unwrap();
        assert_eq!(fs::read(&c).unwrap(), shift_jis("8～16、です"));
        // The same sign needs no replacement.
        let same = plan(&folder, &query("〜"), "〜");
        assert_eq!(same, []);
        // The user converted the open document to UTF-8, and did not save it yet.
        let contents = Contents::new("8〜16、です", Format::default());
        let unsaved = HashMap::from([(Arc::from(c.as_path()), contents)]);
        let index = folder.open().index();
        let files = index.replace(&query("8〜16"), "7〜15", &unsaved, &control);
        assert_eq!(files.unwrap()[0].excerpts[0].text, "7〜15、です");
    }

    #[test]
    fn the_undo_restores_the_bytes_in_each_encoding() {
        for encoding in [
            Encoding::Utf8,
            Encoding::Utf8WithMark,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
            Encoding::ShiftJis,
            Encoding::EucJp,
        ] {
            // Without the replaced text, the bytes do not decide the encoding.
            for rest in ["一覧", "a", ""] {
                let folder = Folder::new(&[("a.md", "")]);
                let path = folder.path("a.md");
                let bytes = encoded(&format!("これは入力{rest}"), encoding);
                fs::write(&path, &bytes).unwrap();
                let files = plan(&folder, &query("これは入力"), "");
                let change = files[0].apply(None).unwrap();
                assert_eq!(fs::read(&path).unwrap(), encoded(rest, encoding));
                change.undo().unwrap();
                assert_eq!(fs::read(&path).unwrap(), bytes, "{encoding:?}: {rest}");
            }
        }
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

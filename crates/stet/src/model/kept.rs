//! The places that the user decided to keep.
//!
//! A decision belongs to a sentence of a file. It has an effect as long as the file
//! contains the same sentence.

use std::{
    collections::BTreeMap,
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use stet_core::{
    Error,
    document::{Contents, Format},
};
use stet_review::{Finding, Rule};

/// The identity of a finding that does not depend on its position in the document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    rule: Rule,
    /// The complete sentences around the finding.
    sentence: String,
    /// The position of the finding in the sentence. The same word can occur twice.
    start: usize,
}

impl Decision {
    /// Describes a finding in a document. `block` is the paragraph that contains it.
    pub fn new(text: &str, block: &Range<usize>, finding: &Finding) -> Self {
        let sentence = sentence(text, block, &finding.range);
        Self {
            rule: finding.rule,
            start: finding.range.start - sentence.start,
            sentence: text[sentence].to_owned(),
        }
    }
}

/// Returns the sentences that contain a range.
fn sentence(text: &str, block: &Range<usize>, range: &Range<usize>) -> Range<usize> {
    let is_end = |index: usize, character: char| match character {
        '。' | '！' | '？' => true,
        '.' | '!' | '?' => text[index + 1..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace),
        _ => false,
    };
    let start = text[block.start..range.start]
        .char_indices()
        .rfind(|(index, character)| is_end(block.start + index, *character))
        .map_or(block.start, |(index, character)| {
            block.start + index + character.len_utf8()
        });
    // The finding can contain the end of its sentence.
    let last = text[range.clone()].chars().next_back();
    let last = range.end - last.map_or(0, char::len_utf8);
    let end = text[last..block.end.max(range.end)]
        .char_indices()
        .find(|(index, character)| is_end(last + index, *character))
        .map_or(block.end.max(range.end), |(index, character)| {
            last + index + character.len_utf8()
        });
    let source = &text[start..end];
    let start = (end - source.trim_start().len()).min(range.start);
    start..(start + text[start..end].trim_end().len()).max(range.end)
}

/// The decisions for all files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Kept {
    files: BTreeMap<PathBuf, Vec<Decision>>,
}

impl Kept {
    /// Reads the decisions. A missing file has none.
    ///
    /// Another version of the app can write a decision that this version cannot read. The
    /// function then keeps the other decisions, and it keeps the original file under
    /// another name.
    ///
    /// # Errors
    ///
    /// Returns an error when macOS cannot read the file or copy it.
    pub fn read(path: &Path) -> Result<Self, Error> {
        let failed = |source| Error::Read {
            path: path.to_owned(),
            source,
        };
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(failed(error)),
        };
        let (kept, is_complete) = Self::from_json(&bytes);
        if !is_complete {
            let copy = unused_copy(path);
            log::warn!(
                "{} has decisions that are not readable. The original is {}",
                path.display(),
                copy.display()
            );
            fs::copy(path, copy).map_err(failed)?;
            kept.write(path)?;
        }
        Ok(kept)
    }

    /// Returns the readable decisions, and whether these are all.
    fn from_json(bytes: &[u8]) -> (Self, bool) {
        let mut kept = Self::default();
        let Ok(files) = serde_json::from_slice::<Map<String, Value>>(bytes) else {
            return (kept, false);
        };
        let mut is_complete = true;
        for (file, decisions) in files {
            let Value::Array(decisions) = decisions else {
                is_complete = false;
                continue;
            };
            for decision in decisions {
                match serde_json::from_value(decision) {
                    Ok(decision) => kept.set(Path::new(&file), &decision, true),
                    Err(_) => is_complete = false,
                }
            }
        }
        (kept, is_complete)
    }

    /// Replaces the file with the decisions in one step.
    ///
    /// # Errors
    ///
    /// Returns an error when the file is not writable.
    pub fn write(&self, path: &Path) -> Result<(), Error> {
        let failed = |source| Error::Write {
            path: path.to_owned(),
            source,
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(failed)?;
        }
        let text = serde_json::to_string(self).map_err(|error| failed(error.into()))?;
        Contents::new(text, Format::default()).write(path, None)
    }

    /// Returns whether the user decided to keep a place.
    pub fn contains(&self, file: &Path, decision: &Decision) -> bool {
        self.files
            .get(file)
            .is_some_and(|decisions| decisions.contains(decision))
    }

    /// Adds a decision, or removes it.
    pub fn set(&mut self, file: &Path, decision: &Decision, is_kept: bool) {
        let decisions = self.files.entry(file.to_owned()).or_default();
        decisions.retain(|known| known != decision);
        if is_kept {
            decisions.push(decision.clone());
        }
        self.files.retain(|_, decisions| !decisions.is_empty());
    }

    /// Follows a file or a folder to its new path.
    pub fn rename(&mut self, from: &Path, to: &Path) {
        self.files = std::mem::take(&mut self.files)
            .into_iter()
            .map(|(path, decisions)| match path.strip_prefix(from) {
                Ok(rest) if rest.as_os_str().is_empty() => (to.to_owned(), decisions),
                Ok(rest) => (to.join(rest), decisions),
                Err(_) => (path, decisions),
            })
            .collect();
    }

    /// Removes all decisions.
    pub fn clear(&mut self) {
        self.files.clear();
    }

    /// Returns the number of decisions.
    pub fn count(&self) -> usize {
        self.files.values().map(Vec::len).sum()
    }
}

/// Returns a name next to a file that no other file has.
fn unused_copy(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let copy = |number: usize| {
        let suffix = if number < 2 {
            String::new()
        } else {
            format!("-{number}")
        };
        path.with_file_name(format!("{stem}-unreadable{suffix}.json"))
    };
    let mut copies = (1..).map(copy);
    copies
        .find(|copy| !copy.exists())
        .unwrap_or_else(|| copy(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentence_of<'a>(text: &'a str, found: &str) -> &'a str {
        let start = text.find(found).unwrap();
        &text[sentence(text, &(0..text.len()), &(start..start + found.len()))]
    }

    #[test]
    fn a_sentence_ends_at_its_punctuation() {
        let text = "Use v1.2 now. You can simply start. Then stop";
        assert_eq!(sentence_of(text, "simply"), "You can simply start.");
        assert_eq!(sentence_of(text, "Use"), "Use v1.2 now.");
        assert_eq!(sentence_of(text, "stop"), "Then stop");
        assert_eq!(sentence_of(text, "start."), "You can simply start.");
        assert_eq!(
            sentence_of(text, "now. You"),
            "Use v1.2 now. You can simply start."
        );
        let text = "保存する。設定を適切に変える。終わり";
        assert_eq!(sentence_of(text, "適切に"), "設定を適切に変える。");
    }

    fn decision(text: &str, found: &str, last: bool) -> Decision {
        let start = if last {
            text.rfind(found)
        } else {
            text.find(found)
        }
        .unwrap();
        let finding = Finding {
            range: start..start + found.len(),
            rule: Rule::VagueWord,
            severity: stet_review::Severity::Suggestion,
            reason: String::new(),
            advice: String::new(),
            replacements: Vec::new(),
        };
        Decision::new(text, &(0..text.len()), &finding)
    }

    #[test]
    fn a_decision_belongs_to_one_place_of_a_sentence() {
        let text = "Simply start, simply.";
        let mut kept = Kept::default();
        let file = Path::new("/a.md");
        kept.set(file, &decision(text, "imply", false), true);
        let moved = format!("A new start. {text}");
        assert!(kept.contains(file, &decision(&moved, "imply", false)));
        assert!(!kept.contains(file, &decision(text, "imply", true)));
        assert!(!kept.contains(Path::new("/b.md"), &decision(text, "imply", false)));
        let changed = "Simply start now, simply.";
        assert!(!kept.contains(file, &decision(changed, "imply", false)));
        kept.set(file, &decision(text, "imply", false), false);
        assert_eq!(kept, Kept::default());
    }

    #[test]
    fn the_decisions_follow_a_file_and_stay_on_the_disk() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new/kept.json");
        assert_eq!(Kept::read(&path).unwrap(), Kept::default());
        let mut kept = Kept::default();
        let decision = decision("Simply start.", "imply", false);
        kept.set(Path::new("/docs/a.md"), &decision, true);
        kept.set(Path::new("/docs/b/c.md"), &decision, true);
        kept.rename(Path::new("/docs/a.md"), Path::new("/docs/z.md"));
        kept.rename(Path::new("/docs/b"), Path::new("/docs/d"));
        kept.write(&path).unwrap();
        let kept = Kept::read(&path).unwrap();
        assert!(kept.contains(Path::new("/docs/z.md"), &decision));
        assert!(kept.contains(Path::new("/docs/d/c.md"), &decision));
        assert_eq!(kept.count(), 2);
    }

    #[test]
    fn a_decision_that_is_not_readable_keeps_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("kept.json");
        let mut kept = Kept::default();
        let decision = decision("Simply start.", "imply", false);
        kept.set(Path::new("/a.md"), &decision, true);
        kept.write(&path).unwrap();
        let known = fs::read_to_string(&path).unwrap();
        let unknown = r#"{"rule":"future-rule","sentence":"s","start":0}"#;
        let mixed = known.replacen("[", &format!("[{unknown},"), 1);
        let mixed = mixed.replacen('{', r#"{"/b.md":1,"#, 1);
        for (text, expected, copy) in [
            (mixed.as_str(), &kept, "kept-unreadable.json"),
            ("[", &Kept::default(), "kept-unreadable-2.json"),
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(Kept::read(&path).unwrap(), *expected);
            // The original stays, and the next start does not copy it again.
            assert_eq!(fs::read_to_string(folder.path().join(copy)).unwrap(), text);
            assert_eq!(Kept::read(&path).unwrap(), *expected);
        }
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 3);
    }

    #[test]
    fn a_write_replaces_the_file_in_one_step() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("kept.json");
        Kept::default().write(&path).unwrap();
        let open = fs::File::open(&path).unwrap();
        let mut kept = Kept::default();
        kept.set(
            Path::new("/a.md"),
            &decision("Simply start.", "imply", false),
            true,
        );
        kept.write(&path).unwrap();
        // The old file stays complete for a reader.
        assert_eq!(io::read_to_string(open).unwrap(), "{}");
    }
}

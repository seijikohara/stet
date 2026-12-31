//! Random edits of the user, and random changes of another application.
//!
//! The application promises that the bytes of a line stay the same until somebody
//! changes the line. The tests check the promise for each order of edits, undo, redo,
//! merges, saves, and decisions between two versions.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::{
    Contents, Document, Edit, Motion, Replacement, Selection, body::Body, conflict::Place,
};
use crate::{testing::Random, text};

/// The line breaks of a file. The last line can have none.
const BREAKS: [&str; 2] = ["\n", "\r\n"];

/// The first character of the names of lines.
const FIRST_NAME: u32 = 0x4E00;

/// The bytes of a character in a name.
const NAME_LENGTH: usize = 3;

/// The content and the line break of a line.
type Line = (String, &'static str);

fn split(source: &str) -> Vec<Line> {
    source
        .split_inclusive('\n')
        .map(|line| {
            let ending = BREAKS.into_iter().rev().find(|end| line.ends_with(end));
            let ending = ending.unwrap_or_default();
            (line[..line.len() - ending.len()].to_owned(), ending)
        })
        .collect()
}

fn join(lines: &[Line]) -> String {
    lines
        .iter()
        .flat_map(|(content, ending)| [content, *ending])
        .collect()
}

fn read(source: &str) -> Contents {
    Contents::from_bytes(source.into()).unwrap()
}

fn written(document: &Document) -> String {
    String::from_utf8(document.contents().to_bytes().unwrap()).unwrap()
}

/// Returns the line break of all lines when it is the same everywhere.
fn uniform(lines: &[Line]) -> Option<&'static str> {
    let mut endings = lines
        .iter()
        .map(|(_, ending)| *ending)
        .filter(|ending| !ending.is_empty());
    let first = endings.next()?;
    endings.all(|ending| ending == first).then_some(first)
}

/// Returns the new line break when the other application converted the file. A line of
/// the base must then have another line break in the file.
fn conversion(base: &[Line], disk: &[Line]) -> Option<&'static str> {
    let new = uniform(disk)?;
    let count = |lines: &[Line], content: &str| {
        let is_new = |line: &&Line| line.0 == content && line.1 == new;
        lines.iter().filter(is_new).count()
    };
    let is_converted = base.iter().all(|(_, ending)| *ending != new)
        || base.iter().any(|(content, ending)| {
            !ending.is_empty() && *ending != new && count(disk, content) > count(base, content)
        });
    is_converted.then_some(new)
}

/// A document, its file, and the line breaks that they can have.
struct Session {
    random: Random,
    document: Document,
    disk: String,
    /// The first text of the document.
    origin: Vec<Line>,
    /// The line breaks that somebody gave to each line with a name.
    given: HashMap<String, BTreeSet<&'static str>>,
    /// The line breaks in the file since the last conversion.
    kinds: BTreeSet<&'static str>,
    names: u32,
    /// The lines with a name that were outside each open conflict at its start.
    outside: HashMap<usize, Vec<String>>,
}

impl Session {
    fn new(random: Random) -> Self {
        let mut session = Self {
            random,
            document: Document::default(),
            disk: String::new(),
            origin: Vec::new(),
            given: HashMap::new(),
            kinds: BTreeSet::new(),
            names: 0,
            outside: HashMap::new(),
        };
        let is_mixed = session.random.below(2) == 0;
        let first = session.line_break();
        for _ in 0..session.random.below(7) {
            let content = if session.random.below(3) == 0 {
                String::new()
            } else {
                session.name()
            };
            let ending = if is_mixed {
                session.line_break()
            } else {
                first
            };
            session.give(&content, ending);
            session.origin.push((content, ending));
        }
        session.disk = join(&session.origin);
        session.document = Document::new(read(&session.disk));
        session
    }

    fn line_break(&mut self) -> &'static str {
        BREAKS[self.random.below(BREAKS.len())]
    }

    /// Returns the content of a new line. No edit of other lines can create it.
    fn name(&mut self) -> String {
        self.names += 1;
        let name = char::from_u32(FIRST_NAME + self.names).unwrap();
        self.given
            .insert([name, name].iter().collect(), BTreeSet::new());
        [name, name].iter().collect()
    }

    /// Records that somebody gave a line break to a line.
    fn give(&mut self, content: &str, ending: &'static str) {
        if !ending.is_empty() {
            self.kinds.insert(ending);
        }
        if let Some(given) = self.given.get_mut(content) {
            given.insert(ending);
        }
    }

    fn position(&mut self) -> usize {
        let text = self.document.text();
        let position = text.floor_char_boundary(self.random.below(text.len() + 1));
        let line = self.document.line_range(position);
        [line.start, position, line.end][self.random.below(3)]
    }

    /// Changes the document as the user does.
    fn edit(&mut self) {
        let before = split(&written(&self.document));
        let text = self.document.text().to_owned();
        let places = places(&self.document);
        let position = self.position();
        self.document.move_to(position, false);
        match self.random.below(7) {
            0 => self.document.replace(None, "x"),
            1 => self.document.replace(None, "\n"),
            2 => {
                let line = self.name() + "\r\n";
                self.document.insert(&line);
            }
            3 => self.document.delete(Motion::Left),
            4 => {
                // One command changes several places.
                let lines = text::lines(&text).filter(|_| self.random.below(2) == 0);
                let replacements = lines.map(|line| Replacement::new(line.start..line.start, "x"));
                self.document.apply(&Edit {
                    replacements: replacements.collect(),
                    selection: Selection::default(),
                });
            }
            5 if uniform(&before).is_some() => {
                // The user pastes a new text for the whole document. One line is new.
                let mut lines = text.split_inclusive('\n').collect::<Vec<_>>();
                let line = self.name() + "\n";
                let index = self.random.below(lines.len());
                lines[index] = &line;
                self.document.select_all();
                self.document.insert(&lines.concat());
            }
            _ => {
                let other = self.position();
                self.document.move_to(other, true);
                self.document.delete(Motion::Left);
            }
        }
        for (content, ending) in split(&written(&self.document)) {
            let old = before.iter().find(|(old, _)| *old == content);
            if let Some((_, old)) = old
                && self.given.contains_key(&content)
                // The other version of a conflict can contain a line a second time.
                && text.matches(&content[..NAME_LENGTH]).count() == 2
                && !old.is_empty()
                && !ending.is_empty()
            {
                assert_eq!(*old, ending, "an edit changed the line {content:?}");
            }
        }
        self.record_line_breaks(&before);
        let mut document = self.document.clone();
        if document.text() != text {
            document.undo();
            assert_eq!(document.text(), text);
            assert_eq!(self::places(&document), places);
        }
    }

    /// Records the line breaks after a step of the user.
    fn record_line_breaks(&mut self, before: &[Line]) {
        let has_line_break = before.iter().any(|(_, ending)| !ending.is_empty());
        for (content, ending) in split(&written(&self.document)) {
            if !has_line_break && !ending.is_empty() {
                // The user wrote the first line break.
                self.kinds.insert(ending);
            }
            // The user can remove the end of a line, and write another one.
            if let Some(given) = self.given.get_mut(&content) {
                given.insert(ending);
            }
        }
    }

    /// Changes the file as another application does.
    fn change_disk(&mut self) {
        let mut lines = split(&self.disk);
        let ending = self.line_break();
        let index = self.random.below(lines.len() + 1);
        let is_after_last = index == lines.len();
        match self.random.below(6) {
            0 if !lines.last().is_some_and(|(_, last)| last.is_empty()) => {
                let name = self.name();
                self.give(&name, ending);
                lines.insert(index, (name, ending));
            }
            1 if !is_after_last && !lines[index].0.is_empty() => {
                lines.remove(index);
            }
            2 if !is_after_last && !lines[index].0.is_empty() => {
                let name = self.name();
                self.give(&name, ending);
                lines[index] = (name, ending);
            }
            3 if !is_after_last && !lines[index].0.is_empty() => {
                lines[index].1 = ending;
                self.give(&lines[index].0, ending);
            }
            4 => {
                for (content, old) in &mut lines {
                    *old = ending;
                    self.give(content, ending);
                }
            }
            5 => {
                if let Some((content, last)) = lines.last_mut()
                    && !content.is_empty()
                {
                    *last = if last.is_empty() { ending } else { "" };
                    self.give(content, last);
                }
            }
            _ => {}
        }
        self.disk = join(&lines);
    }

    /// Adds the changes of the other application to the document.
    fn check_file(&mut self) {
        let (saved, disk) = (self.document.saved_contents(), read(&self.disk));
        if saved == disk {
            return;
        }
        let base = split(&String::from_utf8(saved.to_bytes().unwrap()).unwrap());
        let theirs = split(&self.disk);
        let ours = split(&written(&self.document));
        if let Some(new) = conversion(&base, &theirs) {
            for (_, ending) in &mut self.origin {
                *ending = if ending.is_empty() { "" } else { new };
            }
            for given in self.given.values_mut() {
                *given = [new, ""].into();
            }
            self.kinds = [new].into();
        }
        let has_changes = self.document.is_modified() || !self.document.conflicts().is_empty();
        let had_conflicts = !self.document.conflicts().is_empty();
        let text = self.document.text().to_owned();
        let old = versions(&self.document);

        self.document.merge(disk);

        if !has_changes {
            assert_eq!(written(&self.document), self.disk);
            assert_eq!(self.document.conflicts(), []);
        }
        let contents = |lines: &[Line]| {
            let contents = lines.iter().map(|(content, ending)| {
                // A line break after the last line is a change of the text.
                (content.clone(), ending.is_empty())
            });
            contents.collect::<Vec<_>>()
        };
        if contents(&base) == contents(&theirs) {
            // The other application changed only the line breaks.
            assert!(had_conflicts || self.document.conflicts().is_empty());
            assert_eq!(self.document.text(), text);
        }
        let known = [ours, theirs].concat();
        let known = known.iter().map(|(content, _)| content);
        let known = known.collect::<HashSet<_>>();
        for (content, _) in split(&written(&self.document)) {
            assert!(known.contains(&content), "the merge created {content:?}");
        }
        for (id, ours) in versions(&self.document) {
            match old.iter().find(|(old, _)| *old == id) {
                Some((_, old)) => assert_eq!(ours, *old, "the merge changed a conflict"),
                None => self.record_conflict(id),
            }
        }
    }

    /// Remembers the lines that no decision about the conflict can remove.
    fn record_conflict(&mut self, id: usize) {
        let conflicts = self.document.conflicts().iter();
        let range = conflicts
            .filter(|conflict| conflict.id == id)
            .map(|conflict| conflict.range.clone())
            .next()
            .unwrap();
        let text = self.document.text();
        let outside = [&text[..range.start], &text[range.end..]].concat();
        // The other version of a conflict can contain a line a second time.
        let is_only = |line: &&str| text.matches(*line).count() == 1;
        let names = outside
            .lines()
            .filter(|line| self.given.contains_key(*line));
        self.outside
            .insert(id, names.filter(is_only).map(str::to_owned).collect());
    }

    /// Selects a version of a conflict.
    fn decide(&mut self) {
        let count = self.document.conflicts().len();
        if count > 0 {
            let index = self.random.below(count);
            if self.random.below(2) == 0 {
                self.document.use_own_version(index);
            } else {
                let before = split(&written(&self.document));
                self.document.use_their_version(index);
                self.record_line_breaks(&before);
            }
        }
    }

    /// Selects the version of the other application for each conflict in a copy.
    fn check_conflicts(&self) {
        let mut end = 0;
        let mut ranges = places(&self.document);
        ranges.sort_by_key(|(_, range)| (range.start, range.end));
        for (_, range) in ranges {
            assert!(end <= range.start && range.start <= range.end, "an overlap");
            end = range.end;
        }
        let source = |range| {
            let mut body = self.document.contents.body.clone();
            body.splice(range, &Body::default())
                .to_source()
                .into_owned()
        };
        let text = self.document.text();
        for (index, conflict) in self.document.conflicts().iter().enumerate() {
            let mut document = self.document.clone();
            document.use_their_version(index);

            let (before, after) = (
                source(0..conflict.range.start),
                source(conflict.range.end..text.len()),
            );
            let now = written(&document);
            let version = now.strip_prefix(&before);
            let version = version.and_then(|rest| rest.strip_suffix(&after));
            let version = version.expect("only the lines of the conflict change");
            let theirs = Body::new(
                conflict.theirs.clone(),
                conflict.endings.clone(),
                super::LineEnding::default(),
            );
            let theirs = theirs.to_source();
            let line_break = version.strip_prefix(&*theirs).unwrap();
            assert!(
                line_break.is_empty()
                    || (BREAKS.contains(&line_break)
                        && !theirs.ends_with('\n')
                        && !after.is_empty())
            );
            for name in &self.outside[&conflict.id] {
                assert!(
                    !text.contains(name) || document.text().contains(name),
                    "the line {name:?} is gone: {text:?}, {conflict:?}"
                );
            }
            let mut others = versions(&self.document);
            others.remove(index);
            assert_eq!(versions(&document), others);
            if document.text() != text {
                document.undo();
                assert_eq!(document.text(), text);
                assert_eq!(versions(&document), others);
            }
        }
    }

    /// Writes the document to the file.
    fn save(&mut self) {
        self.check_file();
        let contents = self.document.contents();
        self.disk = String::from_utf8(contents.to_bytes().unwrap()).unwrap();
        self.document.mark_saved(contents);
        assert!(!self.document.is_modified());
        assert_eq!(read(&self.disk), self.document.saved_contents());
    }

    fn step(&mut self) {
        match self.random.below(12) {
            0..4 => self.edit(),
            4 | 5 => self.change_disk(),
            6 | 7 => self.check_file(),
            8 => self.save(),
            9 => self.document.undo(),
            10 => self.document.redo(),
            _ => self.decide(),
        }
        self.check();
        self.check_conflicts();
    }

    fn check(&self) {
        let now = written(&self.document);
        for (content, ending) in split(&now) {
            assert!(ending.is_empty() || self.kinds.contains(ending), "{now:?}");
            if let Some(given) = self.given.get(&content) {
                assert!(ending.is_empty() || given.contains(ending), "{now:?}");
            }
        }
        let mut document = self.document.clone();
        let mut steps = 0;
        while document.can_undo() {
            document.undo();
            steps += 1;
        }
        assert_eq!(written(&document), join(&self.origin));
        for _ in 0..steps {
            document.redo();
        }
        assert_eq!(written(&document), now);
        assert_eq!(document.conflicts(), self.document.conflicts());
    }
}

fn places(document: &Document) -> Vec<Place> {
    let conflicts = document.conflicts().iter();
    conflicts
        .map(|conflict| (conflict.id, conflict.range.clone()))
        .collect()
}

/// Returns the version of the user for each conflict.
fn versions(document: &Document) -> Vec<(usize, String)> {
    let places = places(document).into_iter();
    places
        .map(|(id, range)| (id, document.text()[range].to_owned()))
        .collect()
}

#[test]
fn only_a_change_of_a_line_changes_its_bytes() {
    const DOCUMENTS: usize = 3000;
    const STEPS: usize = 30;
    let mut random = Random::new();
    for _ in 0..DOCUMENTS {
        let mut session = Session::new(random);
        for _ in 0..STEPS {
            session.step();
        }
        random = session.random;
    }
}

/// The files can contain empty lines, equal lines, and a `\r` without a `\n`.
#[test]
fn every_file_keeps_its_bytes() {
    const DOCUMENTS: usize = 3000;
    let mut random = Random::new();
    for _ in 0..DOCUMENTS {
        let [base, theirs] = [(); 2].map(|()| random.document().concat());
        let mut document = Document::new(read(&base));
        assert_eq!(written(&document), base);

        document.merge(read(&theirs));
        assert_eq!(document.conflicts(), []);
        assert_eq!(written(&document), theirs);
        document.undo();
        assert_eq!(document.text(), read(&base).text());
        document.redo();
        assert_eq!(written(&document), theirs);

        for _ in 0..3 {
            let length = document.text().len() + 1;
            let anchor = random.below(length);
            let head = random.below(length);
            document.select(Selection { anchor, head });
            document.replace(None, random.part());
            let contents = document.contents();
            let disk = Contents::from_bytes(contents.to_bytes().unwrap()).unwrap();
            document.mark_saved(contents);
            assert_eq!(disk, document.saved_contents());
        }
        let edited = written(&document);
        document.merge(read(&base));
        while document.can_undo() {
            document.undo();
        }
        assert_eq!(document.text(), read(&base).text());
        while document.can_redo() {
            document.redo();
        }
        assert_eq!(written(&document), base, "{edited:?}");
    }
}

//! Undo and redo.

use super::{
    body::{Body, LineEnding},
    conflict::{Place, Tracked},
    edit::{Edit, Selection},
};

/// The origin of an edit. Consecutive edits of the same origin form one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// The keyboard or an input method.
    Typing,
    /// The Delete keys.
    Deleting,
    /// A command. Every command is a step of its own.
    Command,
}

/// A change at one place.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Splice {
    /// The position after the splices before this one.
    start: usize,
    removed: Body,
    inserted: Body,
}

impl Splice {
    fn end(&self) -> usize {
        self.start + self.inserted.text().len()
    }

    fn has_no_effect(&self) -> bool {
        self.removed == self.inserted
    }
}

/// A change that the user undoes at once.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    splices: Vec<Splice>,
    origin: Origin,
    before: Selection,
    after: Selection,
    /// The conflicts before the step, or after it when the user reverted the step.
    places: Vec<Place>,
}

/// The steps that the user can undo and redo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Whether the next edit starts a new step.
    is_sealed: bool,
}

impl History {
    /// Applies an edit to the text and records it. `first` is the line break for a
    /// text that has none.
    pub(super) fn apply(
        &mut self,
        mut text: Tracked<'_>,
        edit: &Edit,
        origin: Origin,
        before: Selection,
        first: LineEnding,
    ) {
        let places = text.places();
        let mut splices = Vec::with_capacity(edit.replacements.len());
        let (mut added, mut removed) = (0, 0);
        for replacement in &edit.replacements {
            let start = replacement.range.start + added - removed;
            let mut range = start..start + replacement.range.len();
            let mut inserted = replacement.inserted(text.body, start, first);
            if !replacement.is_from_file()
                && inserted.endings().is_empty()
                && let Some(kept) = text.body.kept_ending(&range)
            {
                range.end += "\n".len();
                inserted = Body::new(replacement.text.clone() + "\n", vec![kept], kept);
            }
            let splice = Splice {
                start,
                removed: text.splice(range, &inserted),
                inserted,
            };
            added += replacement.text.len();
            removed += replacement.range.len();
            if !splice.has_no_effect() {
                splices.push(splice);
            }
        }
        if splices.is_empty() {
            return;
        }
        self.redo.clear();
        if !self.extend_last(&mut text, &splices, origin, edit.selection) {
            self.undo.push(Step {
                splices,
                origin,
                before,
                after: edit.selection,
                places,
            });
        }
        self.is_sealed = false;
    }

    /// Adds an edit to the last step. Returns `false` when the edit needs a step
    /// of its own.
    fn extend_last(
        &mut self,
        text: &mut Tracked<'_>,
        splices: &[Splice],
        origin: Origin,
        after: Selection,
    ) -> bool {
        let Some(step) = self.undo.last_mut() else {
            return false;
        };
        let ([last], [new]) = (step.splices.as_mut_slice(), splices) else {
            return false;
        };
        if self.is_sealed || step.origin != origin {
            return false;
        }
        let new_end = new.start + new.removed.text().len();
        // A deletion can insert the line break that the first line keeps.
        let removes_only = last.inserted.text().is_empty() && new.inserted.text().is_empty();
        match origin {
            // An input method replaces the end of the text that it inserted.
            Origin::Typing
                if new.start >= last.start
                    && new_end == last.end()
                    && !new.inserted.text().contains('\n')
                    && !last.inserted.text().ends_with('\n') =>
            {
                let range = new.start - last.start..last.inserted.text().len();
                last.inserted.splice(range, &new.inserted);
            }
            Origin::Deleting if removes_only && new_end == last.start => {
                last.removed.splice(0..0, &new.removed);
                last.start = new.start;
            }
            Origin::Deleting if removes_only && new.start == last.start => {
                let end = last.removed.text().len();
                last.removed.splice(end..end, &new.removed);
            }
            _ => return false,
        }
        step.after = after;
        if last.has_no_effect() {
            // The user canceled the text of an input method.
            text.restore(&step.places);
            self.undo.pop();
        }
        true
    }

    /// Makes the next edit a new step.
    pub(super) const fn seal(&mut self) {
        self.is_sealed = true;
    }

    /// Changes the line break of all lines in all steps.
    pub(super) fn set_endings(&mut self, ending: LineEnding) {
        let steps = self.undo.iter_mut().chain(&mut self.redo);
        for splice in steps.flat_map(|step| &mut step.splices) {
            splice.removed.set_endings(ending);
            splice.inserted.set_endings(ending);
        }
    }

    pub(super) const fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(super) const fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reverts the last step, and returns the selection before it.
    pub(super) fn undo(&mut self, mut text: Tracked<'_>) -> Option<Selection> {
        let mut step = self.undo.pop()?;
        let places = text.places();
        for splice in step.splices.iter().rev() {
            text.splice(splice.start..splice.end(), &splice.removed);
        }
        text.restore(&std::mem::replace(&mut step.places, places));
        let selection = step.before;
        self.redo.push(step);
        self.seal();
        Some(selection)
    }

    /// Applies the last reverted step, and returns the selection after it.
    pub(super) fn redo(&mut self, mut text: Tracked<'_>) -> Option<Selection> {
        let mut step = self.redo.pop()?;
        let places = text.places();
        for splice in &step.splices {
            let end = splice.start + splice.removed.text().len();
            text.splice(splice.start..end, &splice.inserted);
        }
        text.restore(&std::mem::replace(&mut step.places, places));
        let selection = step.after;
        self.undo.push(step);
        self.seal();
        Some(selection)
    }
}

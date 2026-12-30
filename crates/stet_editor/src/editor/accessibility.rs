//! The text and the insertion point for assistive technology, such as VoiceOver.
//!
//! AccessKit answers the questions of macOS about a text only when the node of the text
//! has children with the role `TextRun`. A run is a visible row of the text, or a line of
//! the source outside the window.

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui_kit::{
    A11ySubtreeBuilder, Bounds, Context, Pixels, Window,
    accesskit::{ActionData, Node, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection},
    size,
};
use stet_core::document::Selection;
use unicode_segmentation::UnicodeSegmentation as _;

use super::{Editor, scroll::Follow};
use crate::{block::Caret, flow::Placed};

/// The largest part of a document in the accessibility tree. GPUI builds the tree again
/// for every frame, so a larger part would delay the typed text.
const TEXT_LIMIT: usize = 128 * 1024;
/// The part in the tree changes only when the insertion point leaves a step.
const STEP: usize = TEXT_LIMIT / 4;
/// The largest number of characters in a run. AccessKit counts them with one byte.
const RUN_LIMIT: usize = u8::MAX as usize;
/// The longest line with a place for every character.
const PLACED_LIMIT: usize = 4 * 1024;

/// The runs of the last frame.
pub(super) type SharedRuns = Rc<RefCell<TextRuns>>;

#[derive(Default)]
pub(super) struct TextRuns {
    runs: Vec<Run>,
    /// The start of the first run in the document.
    start: usize,
    selection: Selection,
    /// Whether the insertion point is at the end of a wrapped row.
    is_row_end: bool,
}

/// A part of a line.
#[derive(Default)]
struct Run {
    node: Option<NodeId>,
    text: String,
    /// The number of bytes of each character.
    lengths: Vec<u8>,
    /// The characters at the start of a word.
    words: Vec<u8>,
    place: Option<Place>,
    /// Whether the next run is in the same row.
    continues: bool,
}

/// The place of a run in the window, in physical pixels.
struct Place {
    bounds: Rect,
    /// The left sides of the characters, relative to the run.
    positions: Vec<f32>,
    widths: Vec<f32>,
}

/// Returns the characters of a line as the reader sees them. AccessKit has no form for a
/// character with more than 255 bytes, so its parts follow each other.
fn characters(line: &str) -> impl Iterator<Item = (usize, &str)> {
    line.grapheme_indices(true).flat_map(|(start, character)| {
        let step = if character.len() > RUN_LIMIT {
            1
        } else {
            usize::MAX
        };
        let mut rest = character;
        std::iter::from_fn(move || {
            let end = rest
                .char_indices()
                .nth(step)
                .map_or(rest.len(), |(end, _)| end);
            let (part, after) = rest.split_at(end);
            let index = start + character.len() - rest.len();
            rest = after;
            (!part.is_empty()).then_some((index, part))
        })
    })
}

/// The place of a character in the window.
type CharacterPlaces<'a> = dyn Fn(Range<usize>) -> Option<Bounds<Pixels>> + 'a;

impl TextRuns {
    /// Adds the runs to the node of the editor.
    pub(super) fn push(&mut self, builder: &mut A11ySubtreeBuilder<'_>) {
        let nodes = (0..self.runs.len())
            .map(|index| builder.synthetic_node_id((self.start, index)))
            .collect::<Vec<_>>();
        for (index, run) in self.runs.iter_mut().enumerate() {
            run.node = Some(nodes[index]);
        }
        for (index, run) in self.runs.iter().enumerate() {
            let mut node = Node::new(Role::TextRun);
            node.set_text_direction(TextDirection::LeftToRight);
            node.set_value(run.text.as_str());
            node.set_character_lengths(run.lengths.as_slice());
            node.set_word_starts(run.words.as_slice());
            if run.continues {
                node.set_next_on_line(nodes[index + 1]);
            }
            if index > 0 && self.runs[index - 1].continues {
                node.set_previous_on_line(nodes[index - 1]);
            }
            if let Some(place) = &run.place {
                node.set_bounds(place.bounds);
                node.set_character_positions(place.positions.as_slice());
                node.set_character_widths(place.widths.as_slice());
            }
            builder.push_child(nodes[index], node);
        }
        let anchor = self.position(self.selection.anchor);
        let focus = self.position(self.selection.head);
        if let (Some(anchor), Some(focus)) = (anchor, focus) {
            let selection = TextSelection { anchor, focus };
            builder.parent_node().set_text_selection(selection);
        }
    }

    /// Adds the runs of a line that starts at `start` in the document.
    fn push_line(&mut self, start: usize, line: &str, scale: f32, place: &CharacterPlaces<'_>) {
        let words = line.unicode_word_indices().map(|(word, _)| word);
        let mut words = words.peekable();
        let mut run = Run::default();
        let mut places = Vec::new();
        for (index, character) in characters(line) {
            let range = start + index..start + index + character.len();
            let area = place(range);
            let previous = places.last().copied().flatten();
            let is_new_row = matches!(
                (previous, area),
                (Some(previous), Some(area)) if Bounds::top(&previous) != area.top()
            );
            let is_full = run.lengths.len() == RUN_LIMIT;
            if is_new_row || is_full {
                run.continues = !is_new_row;
                self.runs.push(run.with_places(&places, scale));
                run = Run::default();
                places.clear();
            }
            if words.next_if_eq(&index).is_some() {
                // The length is at most `RUN_LIMIT`.
                run.words.push(run.lengths.len() as u8);
            }
            run.text.push_str(character);
            run.lengths.push(character.len() as u8);
            places.push(area);
        }
        self.runs.push(run.with_places(&places, scale));
    }

    /// Returns the texts of the runs.
    #[cfg(test)]
    pub(super) fn texts(&self) -> Vec<String> {
        self.runs.iter().map(|run| run.text.clone()).collect()
    }

    pub(super) fn position(&self, index: usize) -> Option<TextPosition> {
        let mut start = self.start;
        let mut last = None;
        for run in &self.runs {
            if index < start {
                break;
            }
            last = Some((run, start));
            start += run.text.len();
            // The next run can start at the same position.
            if index == start && (run.continues || self.is_row_end) {
                break;
            }
        }
        let (run, start) = last?;
        let mut length = 0;
        let characters = run.lengths.iter().take_while(|character| {
            length += usize::from(**character);
            start + length <= index
        });
        Some(TextPosition {
            node: run.node?,
            character_index: characters.count(),
        })
    }

    /// Returns the byte in the document for a position in the last frame.
    pub(super) fn index(&self, position: TextPosition) -> Option<usize> {
        let mut start = self.start;
        for run in &self.runs {
            if run.node == Some(position.node) {
                let characters = run.lengths.get(..position.character_index)?;
                let length = characters.iter().map(|length| usize::from(*length));
                return Some(start + length.sum::<usize>());
            }
            start += run.text.len();
        }
        None
    }
}

impl Run {
    fn with_places(mut self, places: &[Option<Bounds<Pixels>>], scale: f32) -> Self {
        let areas = places.iter().copied().collect::<Option<Vec<_>>>();
        let areas = areas.unwrap_or_default();
        self.place = areas
            .iter()
            .copied()
            .reduce(|all, area| all.union(&area))
            .map(|all| Place {
                bounds: Rect {
                    x0: f64::from(all.left().as_f32() * scale),
                    y0: f64::from(all.top().as_f32() * scale),
                    x1: f64::from(all.right().as_f32() * scale),
                    y1: f64::from(all.bottom().as_f32() * scale),
                },
                positions: areas
                    .iter()
                    .map(|area| (area.left() - all.left()).as_f32() * scale)
                    .collect(),
                widths: areas
                    .iter()
                    .map(|area| area.size.width.as_f32() * scale)
                    .collect(),
            });
        self
    }
}

impl Editor {
    /// Collects the text around the insertion point for the accessibility tree of the
    /// frame.
    pub(super) fn update_text_runs(&self, window: &Window) {
        let mut runs = TextRuns {
            selection: self.document.selection(),
            is_row_end: self.is_row_end,
            ..TextRuns::default()
        };
        if window.is_a11y_active() {
            self.collect_text_runs(&mut runs, window.scale_factor());
        }
        *self.text_runs.borrow_mut() = runs;
    }

    fn collect_text_runs(&self, runs: &mut TextRuns, scale: f32) {
        let text = self.document.text();
        let blocks = &self.frame.blocks;
        let range = self.accessible_range();
        runs.start = range.start;
        let mut start = range.start;
        for line in text[range.clone()].split_inclusive('\n') {
            let end = start + line.len();
            let block = blocks
                .iter()
                .find(|block| (block.start..self.markdown.range(block.index).end).contains(&start))
                .filter(|_| line.len() <= PLACED_LIMIT);
            runs.push_line(start, line, scale, &|range| {
                self.character_place(block?, &range)
            });
            start = end;
        }
        if start == text.len() && (text.is_empty() || text.ends_with('\n')) {
            // The insertion point after the last line break needs a run.
            runs.runs.push(Run::default());
        }
    }

    /// Returns the complete lines around the insertion point.
    fn accessible_range(&self) -> Range<usize> {
        let text = self.document.text();
        if text.len() <= TEXT_LIMIT {
            return 0..text.len();
        }
        let head = self.document.selection().head;
        let middle = (head / STEP) * STEP;
        let start = middle.saturating_sub(TEXT_LIMIT / 2);
        let end = (middle + TEXT_LIMIT / 2).min(text.len());
        let start = self
            .document
            .line_range(text.floor_char_boundary(start))
            .start;
        let end = self.document.line_range(text.floor_char_boundary(end)).end;
        start..end
    }

    /// Returns the place of a character of a visible block in the window.
    fn character_place(&self, block: &Placed, range: &Range<usize>) -> Option<Bounds<Pixels>> {
        let start = block
            .layout
            .caret(Caret::at(range.start - block.start), block.scroll)?;
        let end = Caret {
            index: range.end - block.start,
            is_row_end: true,
        };
        let end = block.layout.caret(end, block.scroll)?;
        let width = if end.top() == start.top() {
            (end.left() - start.left()).max(Pixels::ZERO)
        } else {
            Pixels::ZERO
        };
        let area = Bounds::new(start.origin, size(width, start.size.height));
        Some(area + self.frame.origin(block))
    }

    /// Selects the text that the assistive technology asks for.
    pub(super) fn on_select_accessible(
        &mut self,
        data: Option<&ActionData>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The positions belong to the last frame. An input method controls the insertion
        // point while it converts the text.
        let Some(ActionData::SetTextSelection(selection)) = data else {
            return;
        };
        if self.document.marked().is_some() {
            return;
        }
        let (anchor, head) = {
            let runs = self.text_runs.borrow();
            (runs.index(selection.anchor), runs.index(selection.focus))
        };
        if let (Some(anchor), Some(head)) = (anchor, head) {
            self.document.select(Selection { anchor, head });
            self.is_row_end = false;
            self.goal = None;
            self.selection_changed(Follow::Caret, window, cx);
        }
    }
}

//! The blocks of a document in a column.
//!
//! Only the blocks near the viewport have a layout. The other blocks have an estimated
//! height. The scroll position is a block and an offset in it, so the visible text stays
//! in place when a block above it gets its real height.

use std::{ops::Range, rc::Rc, sync::Arc};

use gpui_kit::{App, Pixels, Window, px};
use stet_core::markdown::{Block, BlockChange, BlockKind, Markdown};

use crate::block::{BlockLayout, Reveal, Setting};

/// The space outside the viewport that also gets a layout, so that a short scroll needs
/// no new one.
const OVERSCAN: Pixels = px(400.);
/// The blocks around the visible ones that keep their layout.
const KEPT_BLOCKS: usize = 300;
/// The width of a Latin letter in relation to its size, for the estimated heights.
const LETTER_WIDTH: f32 = 0.48;

/// The state of one block.
#[derive(Debug)]
struct Entry {
    block: Arc<Block>,
    /// The height, or an estimate before the first layout.
    height: Pixels,
    layout: Option<Rc<BlockLayout>>,
    /// The visible marks in the layout.
    reveal: Reveal,
    /// Whether the user opened the front matter.
    is_open: bool,
    /// The distance that the user scrolled the block to the side.
    scroll: Pixels,
}

/// The values that the layout of the blocks needs.
#[derive(Clone)]
pub(crate) struct Source<'a> {
    pub markdown: &'a Markdown,
    pub setting: Setting<'a>,
    /// The part of the document with visible marks.
    pub revealed: Option<Range<usize>>,
}

/// The visible part of the column.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Viewport {
    pub height: Pixels,
    /// The space above the first block and below the last one.
    pub padding: Pixels,
}

/// A visible block.
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    pub index: usize,
    /// The start of the block in the document.
    pub start: usize,
    /// The distance from the top of the viewport.
    pub top: Pixels,
    pub scroll: Pixels,
    pub layout: Rc<BlockLayout>,
}

impl Placed {
    pub(crate) fn bottom(&self) -> Pixels {
        self.top + self.layout.height
    }
}

/// The blocks and the scroll position.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    entries: Vec<Entry>,
    /// The first visible block.
    first: usize,
    /// The part of the first visible block above the viewport. The offset of the first
    /// block of the document is negative when the space above it is visible.
    offset: Pixels,
    /// The blocks that keep their layout.
    kept: Range<usize>,
}

impl Flow {
    /// Shows another document from its start.
    pub(crate) fn open(&mut self, markdown: &Markdown, setting: Setting<'_>) {
        self.entries = markdown
            .blocks()
            .iter()
            .map(|block| Entry::new(block, setting))
            .collect();
        self.first = 0;
        self.offset = -Pixels::MAX;
        self.kept = 0..0;
    }

    /// Removes the layouts after a change of the style or of the width.
    pub(crate) fn invalidate(&mut self, setting: Setting<'_>) {
        for entry in &mut self.entries {
            entry.layout = None;
            entry.height = estimate(&entry.block, setting);
            entry.scroll = px(0.);
        }
        if let Some(first) = self.entries.get(self.first) {
            self.offset = self.offset.min(first.height);
        }
    }

    /// Replaces the changed blocks after an edit, and returns the old ones.
    pub(crate) fn update(
        &mut self,
        change: &BlockChange,
        markdown: &Markdown,
        setting: Setting<'_>,
    ) -> Vec<Arc<Block>> {
        let blocks = &markdown.blocks()[change.new.clone()];
        let new = blocks.iter().map(|block| Entry::new(block, setting));
        let old = self
            .entries
            .splice(change.old.clone(), new)
            .collect::<Vec<_>>();
        // The first changed block is usually the same block with other text.
        if let (Some(old), Some(new)) = (old.first(), self.entries.get_mut(change.new.start))
            && !change.new.is_empty()
        {
            new.scroll = old.scroll;
            new.is_open = old.is_open;
            new.height = old.height;
        }
        if change.old.end <= self.first && change.old.start < self.first {
            self.first = self.first + change.new.len() - change.old.len();
        }
        self.first = self.first.min(self.entries.len().saturating_sub(1));
        old.into_iter().map(|entry| entry.block).collect()
    }

    /// Returns the layout of a block.
    pub(crate) fn layout(
        &mut self,
        index: usize,
        source: &Source<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<BlockLayout> {
        let entry = &mut self.entries[index];
        let range = source.markdown.range(index);
        let revealed = source.revealed.as_ref().and_then(|revealed| {
            // The end of the block is the start of the next one.
            let is_last = index + 1 == source.markdown.blocks().len();
            let is_touched = revealed.start <= range.end
                && range.start <= revealed.end
                && (revealed.start < range.end || is_last);
            is_touched.then(|| {
                revealed.start.saturating_sub(range.start)
                    ..revealed.end.min(range.end) - range.start
            })
        });
        let reveal = if revealed.is_none() && !entry.is_open {
            Reveal::default()
        } else {
            Reveal::new(&entry.block, revealed.as_ref(), entry.is_open)
        };
        if let Some(layout) = &entry.layout
            && entry.reveal == reveal
            && layout.waiting.is_empty()
        {
            return Rc::clone(layout);
        }
        let layout = BlockLayout::new(&entry.block, reveal, source.setting, window, cx);
        entry.reveal = reveal;
        entry.height = layout.height;
        entry.layout = Some(Rc::clone(&layout));
        let limit = layout.wide.map_or(px(0.), |wide| wide.limit());
        entry.scroll = entry.scroll.min(limit);
        layout
    }

    /// Moves the content by a distance. A positive distance shows later text.
    pub(crate) fn scroll_by(&mut self, distance: Pixels) {
        self.offset += distance;
    }

    /// Scrolls so that a position in a block is at a distance from the top.
    pub(crate) fn scroll_to(&mut self, index: usize, y: Pixels, distance: Pixels) {
        self.first = index.min(self.entries.len().saturating_sub(1));
        self.offset = y - distance;
    }

    /// Scrolls to a distance from the start of the column. Blocks without a layout have
    /// their estimated height.
    pub(crate) fn scroll_to_distance(&mut self, distance: Pixels, viewport: Viewport) {
        let mut rest = distance - viewport.padding;
        self.first = 0;
        for (index, entry) in self.entries.iter().enumerate() {
            self.first = index;
            if rest < entry.height {
                break;
            }
            rest -= entry.height;
        }
        self.offset = rest;
    }

    /// Returns the distance from the start of the column to the viewport, and the height
    /// of the column.
    pub(crate) fn extent(&self, viewport: Viewport) -> (Pixels, Pixels) {
        let sum = |entries: &[Entry]| entries.iter().map(|entry| entry.height).sum::<Pixels>();
        let above = sum(&self.entries[..self.first]);
        let distance = viewport.padding + above + self.offset;
        let height = above + sum(&self.entries[self.first..]) + viewport.padding * 2.;
        (distance.max(px(0.)), height.max(viewport.height))
    }

    pub(crate) fn position(&self) -> (usize, Pixels) {
        (self.first, self.offset.max(px(0.)))
    }

    /// Returns the visible blocks. The function first corrects a scroll position outside
    /// the document.
    pub(crate) fn place(
        &mut self,
        viewport: Viewport,
        source: &Source<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Placed> {
        self.settle(viewport, source, window, cx);
        let mut placed = Vec::new();
        let mut top = -self.offset;
        let mut index = self.first;
        while index < self.entries.len() && top < viewport.height + OVERSCAN {
            let layout = self.layout(index, source, window, cx);
            let height = layout.height;
            placed.push(Placed {
                index,
                start: source.markdown.range(index).start,
                top,
                scroll: self.entries[index].scroll,
                layout,
            });
            top += height;
            index += 1;
        }
        let mut above = self.offset;
        for index in (0..self.first).rev() {
            if above >= OVERSCAN {
                break;
            }
            above += self.layout(index, source, window, cx).height;
        }
        self.evict(self.first..index);
        placed
    }

    /// Returns the distance between the top of the window and the top of a block. The
    /// function returns `None` for a block that is more than one window away.
    pub(crate) fn top_of(
        &mut self,
        index: usize,
        viewport: Viewport,
        source: &Source<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Pixels> {
        // The space above the first block of the document has a limit.
        let mut top = if self.first == 0 {
            (-self.offset).min(viewport.padding)
        } else {
            -self.offset
        };
        if index < self.first {
            for index in (index..self.first).rev() {
                if top < -viewport.height {
                    return None;
                }
                top -= self.layout(index, source, window, cx).height;
            }
        } else {
            for index in self.first..index {
                if top > viewport.height * 2. {
                    return None;
                }
                top += self.layout(index, source, window, cx).height;
            }
        }
        Some(top)
    }

    /// Returns the block at a distance from the top of the window, and the top of the
    /// block. Outside the document, the function returns the first or the last block.
    pub(crate) fn block_near(
        &mut self,
        distance: Pixels,
        source: &Source<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> (usize, Pixels) {
        let mut index = self.first;
        let mut top = -self.offset;
        while distance < top && index > 0 {
            index -= 1;
            top -= self.layout(index, source, window, cx).height;
        }
        while index + 1 < self.entries.len() {
            let height = self.layout(index, source, window, cx).height;
            if distance < top + height {
                break;
            }
            top += height;
            index += 1;
        }
        (index, top)
    }

    fn settle(
        &mut self,
        viewport: Viewport,
        source: &Source<'_>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.settle_start(source, window, cx);
        while self.first + 1 < self.entries.len() {
            let height = self.layout(self.first, source, window, cx).height;
            if self.offset < height {
                break;
            }
            self.offset -= height;
            self.first += 1;
        }
        let mut bottom = -self.offset.max(-viewport.padding);
        let mut index = self.first;
        while index < self.entries.len() && bottom < viewport.height {
            bottom += self.layout(index, source, window, cx).height;
            index += 1;
        }
        let gap = viewport.height - viewport.padding - bottom;
        if index == self.entries.len() && gap > px(0.) {
            self.offset -= gap;
            self.settle_start(source, window, cx);
        }
        if self.first == 0 {
            self.offset = self.offset.max(-viewport.padding);
        }
    }

    /// Moves the first block up until the offset is inside it.
    fn settle_start(&mut self, source: &Source<'_>, window: &mut Window, cx: &mut App) {
        while self.offset < px(0.) && self.first > 0 {
            self.first -= 1;
            let height = self.layout(self.first, source, window, cx).height;
            self.offset += height;
        }
    }

    /// Removes the layouts that are far from the visible blocks.
    fn evict(&mut self, visible: Range<usize>) {
        if self.kept.start <= visible.start && visible.end <= self.kept.end {
            return;
        }
        self.kept = visible.start.saturating_sub(KEPT_BLOCKS)..visible.end + KEPT_BLOCKS;
        for (index, entry) in self.entries.iter_mut().enumerate() {
            if !self.kept.contains(&index) {
                entry.layout = None;
            }
        }
    }

    pub(crate) fn scroll_of(&self, index: usize) -> Pixels {
        self.entries[index].scroll
    }

    /// Scrolls a block to the side, and returns whether its position changed.
    pub(crate) fn scroll_block(&mut self, index: usize, scroll: Pixels) -> bool {
        let entry = &mut self.entries[index];
        let wide = entry.layout.as_ref().and_then(|layout| layout.wide);
        let limit = wide.map_or(px(0.), |wide| wide.limit());
        let scroll = scroll.clamp(px(0.), limit);
        let has_changed = scroll != entry.scroll;
        entry.scroll = scroll;
        has_changed
    }

    /// Opens or closes the front matter.
    pub(crate) fn toggle(&mut self, index: usize) {
        self.entries[index].is_open = !self.entries[index].is_open;
    }
}

impl Entry {
    fn new(block: &Arc<Block>, setting: Setting<'_>) -> Self {
        Self {
            block: Arc::clone(block),
            height: estimate(block, setting),
            layout: None,
            reveal: Reveal::default(),
            is_open: false,
            scroll: px(0.),
        }
    }
}

/// Returns the approximate height of a block without shaping its text.
fn estimate(block: &Block, setting: Setting<'_>) -> Pixels {
    let style = setting.style;
    let line = style.text_size * style.line_height;
    let count = block.source.lines().count().max(1);
    match block.kind {
        BlockKind::Blank | BlockKind::FrontMatter => line,
        BlockKind::Code(_) | BlockKind::Html => line * 0.8 * count,
        BlockKind::Table(_) => line * 1.25 * count,
        _ => {
            let width = setting.width.max(style.text_size);
            let rows = block.source.lines().map(|text| {
                // A character outside ASCII usually has the width of two letters.
                let letters = text
                    .chars()
                    .map(|letter| if letter.is_ascii() { 1 } else { 2 });
                let length = style.text_size * LETTER_WIDTH * letters.sum::<usize>();
                (length / width).ceil().max(1.) as usize
            });
            line * rows.sum::<usize>().max(1)
        }
    }
}

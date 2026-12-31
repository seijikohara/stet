//! The structure of a Markdown document.

mod block;
mod builder;
mod callout;
mod inline;
mod presentation;
#[cfg(test)]
mod tests;

use std::{ops::Range, sync::Arc};

pub use self::{
    block::{
        Alignment, Block, BlockKind, Callout, CalloutTitle, Code, Container, Definition, Item,
        Link, LinkKind, Span, Style, Table,
    },
    presentation::{Presentation, Run, TextStyle},
};

/// The blocks of a document.
///
/// The blocks cover every byte of the text, and each block has complete lines.
/// When the text ends with a line break, the last block is the empty line after
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Markdown {
    blocks: Vec<Arc<Block>>,
    /// The position of each block in the text.
    starts: Vec<usize>,
}

/// The blocks that an update replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockChange {
    /// The indexes before the update.
    pub old: Range<usize>,
    /// The indexes after the update.
    pub new: Range<usize>,
}

impl Markdown {
    /// Parses a text.
    pub fn parse(text: &str) -> Self {
        let blocks = builder::blocks(text)
            .into_iter()
            .map(Arc::new)
            .collect::<Vec<_>>();
        let starts = blocks
            .iter()
            .scan(0, |end, block| {
                let start = *end;
                *end += block.source.len();
                Some(start)
            })
            .collect();
        Self { blocks, starts }
    }

    /// Parses the new text of the same document.
    ///
    /// The blocks outside the returned change are equal to the old ones, and they
    /// share the memory. The UI has to draw only the blocks inside the change.
    pub fn update(&mut self, text: &str) -> BlockChange {
        let old = std::mem::replace(self, Self::parse(text));
        let same_at_start = self
            .blocks
            .iter_mut()
            .zip(&old.blocks)
            .map(|(new, old)| share(new, old))
            .take_while(|is_shared| *is_shared)
            .count();
        let same_at_end = self.blocks[same_at_start..]
            .iter_mut()
            .rev()
            .zip(old.blocks[same_at_start..].iter().rev())
            .map(|(new, old)| share(new, old))
            .take_while(|is_shared| *is_shared)
            .count();
        BlockChange {
            old: same_at_start..old.blocks.len() - same_at_end,
            new: same_at_start..self.blocks.len() - same_at_end,
        }
    }

    /// Returns the blocks in the order of the text.
    pub fn blocks(&self) -> &[Arc<Block>] {
        &self.blocks
    }

    /// Returns the bytes of a block in the text.
    ///
    /// # Panics
    ///
    /// Panics when the document has no block with this index.
    pub fn range(&self, index: usize) -> Range<usize> {
        let start = self.starts[index];
        start..start + self.blocks[index].source.len()
    }

    /// Returns the index of the block that contains a position in the text.
    pub fn block_at(&self, position: usize) -> usize {
        self.starts
            .partition_point(|start| *start <= position)
            .saturating_sub(1)
    }
}

/// Replaces a new block with the old one when they are equal.
fn share(new: &mut Arc<Block>, old: &Arc<Block>) -> bool {
    let is_equal = new == old;
    if is_equal {
        *new = Arc::clone(old);
    }
    is_equal
}

//! Gathering a chapter's text and the spans of the blocks it is laid out as.
//!
//! What markup means is the flattener's; this owns the string being built,
//! where each block of it starts and ends, and where the ids the table of
//! contents points at fall.

use std::ops::Range;

use crate::reader::{Block, BlockKind};

/// What separates one block from the next, and what a `<br>` becomes. The
/// splitter already ends a sentence here, so no sentence crosses a block.
pub(crate) const LINE_BREAK: char = '\n';

/// A chapter's XHTML, flattened.
pub(crate) struct Flattened {
    /// The text, its blocks joined by newlines.
    pub text: String,
    /// Where each block sits, in order.
    pub blocks: Vec<Block>,
    /// Every `id` the markup carried, and the byte it stands before, which
    /// is what a table of contents entry naming a fragment resolves to.
    pub anchors: Vec<(String, usize)>,
}

/// The text and blocks as they are gathered.
#[derive(Default)]
pub(crate) struct Blocks {
    text: String,
    placed: Vec<Block>,
    anchors: Vec<(String, usize)>,
    /// Ids gathered but not yet placed, each with the byte of the block
    /// being gathered that it stood before.
    unplaced: Vec<(String, usize)>,
    open: Option<BlockKind>,
    gathered: String,
}

impl Blocks {
    pub const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open(&mut self, kind: BlockKind) {
        self.close();
        self.open = Some(kind);
    }

    /// Places what has been gathered, if it is anything. A block that
    /// gathered no text is dropped, which is what makes spacing markup -
    /// an empty paragraph, a wrapper around another block - vanish.
    pub fn close(&mut self) {
        let Some(kind) = self.open.take() else {
            return;
        };
        // Taken out and put back so that `place` may borrow the rest,
        // which keeps the buffer's capacity for the next block.
        let mut gathered = std::mem::take(&mut self.gathered);
        if let Some(span) = self.place(&gathered) {
            self.placed.push(Block { kind, span });
        }
        gathered.clear();
        self.gathered = gathered;
    }

    /// A block that holds no text sits at the boundary between the blocks
    /// either side of it, so it needs no line of its own.
    pub fn mark(&mut self, kind: BlockKind) {
        self.close();
        let at = self.text.len();
        self.resolve_anchors(at);
        self.placed.push(Block { kind, span: at..at });
    }

    /// Ends a line inside the block being gathered. The splitter cuts here,
    /// so verse laid out with breaks reads line by line.
    pub fn break_line(&mut self) {
        self.gathered.push(LINE_BREAK);
    }

    /// Records an id against the byte of this block it stands before, so
    /// that a table of contents entry naming a sentence inside a block
    /// resolves to that sentence rather than to the block.
    pub fn anchor(&mut self, id: String) {
        self.unplaced.push((id, self.gathered.len()));
    }

    /// Adds text to the block being gathered. Whitespace collapses to a
    /// single space where the markup had any and to nothing where it had
    /// none, which is what keeps an unspaced Chinese run unspaced across an
    /// inline tag. Preformatted text is added as it stands.
    pub fn write(&mut self, raw: &str, verbatim: bool) {
        if verbatim {
            self.gathered.push_str(raw);
            return;
        }
        let mut spaced = false;
        for character in raw.chars() {
            if character.is_whitespace() {
                spaced = true;
                continue;
            }
            if std::mem::take(&mut spaced) {
                self.separate();
            }
            self.gathered.push(character);
        }
        if spaced {
            self.separate();
        }
    }

    pub fn finish(mut self) -> Flattened {
        self.close();
        self.resolve_anchors(self.text.len());
        // Both grew by doubling and are about to be held for a session.
        self.text.shrink_to_fit();
        self.placed.shrink_to_fit();
        Flattened {
            text: self.text,
            blocks: self.placed,
            anchors: self.anchors,
        }
    }

    fn separate(&mut self) {
        if !self.gathered.is_empty() && !self.gathered.ends_with(char::is_whitespace) {
            self.gathered.push(' ');
        }
    }

    /// Places what a block gathered, trimmed, and answers where it landed.
    ///
    /// The trim moves every byte the ids were recorded against, and a block
    /// that gathered nothing at all is dropped - which is why the offsets
    /// are clamped into what is actually placed here rather than at the
    /// point they were taken. A dropped block clamps them all to nothing,
    /// so its ids resolve wherever the text after them is placed.
    fn place(&mut self, gathered: &str) -> Option<Range<usize>> {
        let body = gathered.trim();
        let lead = gathered.len() - gathered.trim_start().len();
        for (_, offset) in &mut self.unplaced {
            *offset = offset.saturating_sub(lead).min(body.len());
        }
        if body.is_empty() {
            return None;
        }
        if !self.text.is_empty() {
            self.text.push(LINE_BREAK);
        }
        let start = self.text.len();
        self.text.push_str(body);
        self.resolve_anchors(start);
        Some(start..self.text.len())
    }

    fn resolve_anchors(&mut self, at: usize) {
        for (id, offset) in self.unplaced.drain(..) {
            self.anchors.push((id, at + offset));
        }
    }
}

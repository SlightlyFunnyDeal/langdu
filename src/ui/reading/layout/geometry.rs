//! Where a unit goes on the page: the cursor that walks a line, and the
//! geometry that decides how long a line is and which way it runs.
//!
//! Only the size of the area reaches here. A page is laid out at its own
//! origin and the widget drawing it offsets the whole, so a page does not
//! need to know where on the screen it was put.

use std::cell::Cell;
use std::ops::Range;

use plurimus::ratatui_core::layout::{Position, Rect};

use super::units::Unit;
use super::{COLUMN_STRIDE, COLUMN_WIDTH, Orientation, Syllable, annotated_advance};
use crate::ui::text::glyph_width;

/// Pixels of a picture as stored that one cell across stands for, which
/// is what its natural size on the page is reckoned at.
const PIXELS_PER_COLUMN: f64 = 8.0;

/// The same, down: a cell is twice as tall as it is wide.
const PIXELS_PER_ROW: f64 = 16.0;

/// What is drawn for a unit: the mark standing in for a block that carries
/// no text, or the bytes of the text its span names.
///
/// One rule for both kinds of unit, so what a mark draws cannot come to
/// differ between where it is placed and where it is written.
pub(super) fn drawn<'a>(text: &'a str, mark: Option<&'a str>, span: &Range<usize>) -> &'a str {
    mark.unwrap_or_else(|| &text[span.clone()])
}

/// The cells a space before `unit` would take, which is none at a line's
/// start: a wrap is what the space would have been.
pub(super) fn lead(cursor: &Cursor, unit: &Unit) -> u16 {
    u16::from(unit.spaced && cursor.along > 0)
}

/// Where the next unit goes, along the line and across the page.
#[derive(Debug, Default)]
pub(super) struct Cursor {
    pub(super) along: u16,
    pub(super) line: u16,
}

impl Cursor {
    pub(super) const fn wrap(&mut self) {
        self.along = 0;
        self.line += 1;
    }
}

/// The cells a picture is drawn across and down, and how many lines or
/// columns of the page it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Framed {
    pub(super) cols: u16,
    pub(super) rows: u16,
    pub(super) lines: u16,
}

/// Rows a horizontal line takes with its readings under it.
const ANNOTATED_ROWS: u16 = 2;

/// Rows a line takes with `syllables` drawn under it.
const fn rows_for(syllables: &[Syllable]) -> u16 {
    if syllables.is_empty() {
        1
    } else {
        ANNOTATED_ROWS
    }
}

/// How a page of cells is divided, in the axis its orientation reads along.
pub(super) struct Geometry<'a> {
    area: Rect,
    orientation: Orientation,
    /// Cells one line or column holds.
    pub(super) capacity: u16,
    /// Lines or columns one page holds.
    pub(super) lines: u16,
    /// The readings drawn under the characters; none in a vertical layout.
    syllables: &'a [Syllable],
    /// The first of `syllables` ending after the byte last asked for: layout
    /// asks in reading order, so the next is found by walking on from here
    /// rather than by a search of the whole chapter per glyph.
    walked: Cell<usize>,
}

impl<'a> Geometry<'a> {
    /// Only the size of `area` is kept: a page is laid out at the origin
    /// and the widget drawing it offsets the whole, so a page does not
    /// need to know where on the screen it was put.
    pub(super) const fn new(
        area: Rect,
        orientation: Orientation,
        syllables: &'a [Syllable],
    ) -> Self {
        let (capacity, lines) = match orientation {
            Orientation::Horizontal => (area.width, area.height / rows_for(syllables)),
            Orientation::Vertical => (area.height, area.width / COLUMN_STRIDE),
        };
        Self {
            area: Rect::new(0, 0, area.width, area.height),
            orientation,
            capacity,
            lines,
            syllables,
            walked: Cell::new(0),
        }
    }

    /// Rows one line takes: two with readings under it.
    const fn rows(&self) -> u16 {
        rows_for(self.syllables)
    }

    /// Cells `text` takes along a line, its first glyph from byte `from`
    /// of the text where it draws the text's own bytes.
    pub(super) fn extent(&self, text: &str, from: Option<usize>) -> u16 {
        text.char_indices()
            .map(|(offset, glyph)| self.advance(glyph, from.map(|from| from + offset)))
            .sum()
    }

    /// Cells `glyph` advances along a line: one down a column, else its
    /// width, or the room its reading takes where it has one.
    fn advance(&self, glyph: char, byte: Option<usize>) -> u16 {
        if self.orientation == Orientation::Vertical {
            return 1;
        }
        byte.and_then(|byte| self.syllable_at(byte)).map_or_else(
            || glyph_width(glyph),
            |syllable| annotated_advance(glyph, &syllable.pinyin),
        )
    }

    /// The syllable drawn under the character at `byte`: walked on to from
    /// the last one asked for, or searched for where `byte` lies behind it.
    fn syllable_at(&self, byte: usize) -> Option<&'a Syllable> {
        let syllables = self.syllables;
        let mut at = self.walked.get();
        if at > 0 && syllables[at - 1].span.end > byte {
            at = syllables.partition_point(|syllable| syllable.span.end <= byte);
        }
        while syllables
            .get(at)
            .is_some_and(|syllable| syllable.span.end <= byte)
        {
            at += 1;
        }
        self.walked.set(at);
        syllables
            .get(at)
            .filter(|syllable| syllable.span.contains(&byte))
    }

    pub(super) const fn position(&self, cursor: &Cursor) -> Position {
        match self.orientation {
            Orientation::Horizontal => Position::new(
                self.area.x + cursor.along,
                self.area.y + cursor.line * self.rows(),
            ),
            // Columns run right to left, the first flush with the right
            // edge and the gutter falling to its left.
            Orientation::Vertical => Position::new(
                self.area.right() - (cursor.line + 1) * COLUMN_STRIDE
                    + (COLUMN_STRIDE - COLUMN_WIDTH),
                self.area.y + cursor.along,
            ),
        }
    }

    /// The cells a picture `natural` pixels in size is drawn in: its size
    /// as stored, shrunk to the page where it is larger, never enlarged.
    pub(super) fn framed(&self, natural: (u32, u32)) -> Framed {
        let (room_cols, room_rows) = match self.orientation {
            Orientation::Horizontal => (self.capacity, self.lines * self.rows()),
            Orientation::Vertical => (self.lines * COLUMN_STRIDE, self.capacity),
        };
        let cols = f64::from(natural.0) / PIXELS_PER_COLUMN;
        let rows = f64::from(natural.1) / PIXELS_PER_ROW;
        let scale = (f64::from(room_cols) / cols)
            .min(f64::from(room_rows) / rows)
            .min(1.0);
        // Clamped to the room, so neither narrowing can wrap.
        let cols = ((cols * scale).round() as u16).clamp(1, room_cols);
        let rows = ((rows * scale).round() as u16).clamp(1, room_rows);
        let lines = match self.orientation {
            Orientation::Horizontal => rows.div_ceil(self.rows()),
            Orientation::Vertical => cols.div_ceil(COLUMN_STRIDE),
        };
        Framed { cols, rows, lines }
    }

    /// Where a picture `framed` goes from line `line` on: centred along the
    /// lines it takes and across them, the columns running right to left
    /// as the text does.
    pub(super) const fn picture_area(&self, line: u16, framed: Framed) -> Rect {
        match self.orientation {
            Orientation::Horizontal => Rect::new(
                self.area.x + self.capacity.saturating_sub(framed.cols) / 2,
                self.area.y + line * self.rows(),
                framed.cols,
                framed.rows,
            ),
            Orientation::Vertical => {
                let across = framed.lines * COLUMN_STRIDE;
                let left = self
                    .area
                    .right()
                    .saturating_sub((line + framed.lines) * COLUMN_STRIDE);
                Rect::new(
                    left + across.saturating_sub(framed.cols) / 2,
                    self.area.y + self.capacity.saturating_sub(framed.rows) / 2,
                    framed.cols,
                    framed.rows,
                )
            }
        }
    }

    /// `unit`, too long for a line of its own, as pieces that each fit one
    /// and the cells each takes.
    ///
    /// Nothing else can place it: what breaks between words has to break
    /// inside this one.
    pub(super) fn cut_up(&self, text: &str, unit: &Unit) -> Vec<(Unit, u16)> {
        let mut pieces = Vec::new();
        let mut rest = unit.span.clone();
        while !rest.is_empty() {
            let end = self.cut(&text[rest.clone()], rest.start) + rest.start;
            let first = pieces.is_empty();
            let piece = Unit {
                span: rest.start..end,
                breaks: unit.breaks && first,
                spaced: unit.spaced && first,
                opens_apart: unit.opens_apart && first,
                stand_in: None,
            };
            let extent = self.extent(&text[piece.span.clone()], Some(rest.start));
            pieces.push((piece, extent));
            rest.start = end;
        }
        pieces
    }

    /// How many bytes of `text`, starting at byte `from` of the text, fill
    /// one line: at least one glyph, so a glyph wider than the line with
    /// its reading still moves the cutting on rather than cutting nothing.
    pub(super) fn cut(&self, text: &str, from: usize) -> usize {
        let mut taken = 0;
        let mut along = 0;
        for (offset, glyph) in text.char_indices() {
            along += self.advance(glyph, Some(from + offset));
            if along > self.capacity && taken > 0 {
                break;
            }
            taken = offset + glyph.len_utf8();
        }
        taken
    }
}

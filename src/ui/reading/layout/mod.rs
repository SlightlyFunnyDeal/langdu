//! Laying a text out as pages of cells.
//!
//! Pure: no ECS and no terminal. What it answers is where every glyph goes,
//! which is what the page draws, what a focus steps through, and what a
//! popover anchors to.

mod geometry;
mod units;

use std::ops::Range;
use std::sync::Arc;

use crate::reader::Block;
use crate::ui::text::{display_width, glyph_width};
use plurimus::ratatui_core::layout::{Position, Rect};

use geometry::{Cursor, Geometry, drawn, lead};
use units::{Shown, Unit, units};

/// Cells across that a column of vertical text takes, with the gutter that
/// separates it from the next.
const COLUMN_STRIDE: u16 = 3;

/// Cells across that one Chinese glyph takes.
pub(crate) const COLUMN_WIDTH: u16 = 2;

/// Cells left after a character drawn over its reading, so one syllable
/// never runs into the next.
const SYLLABLE_GAP: u16 = 1;

/// A character's reading, drawn on the row under it when a line is laid
/// out with pinyin.
#[derive(Debug, PartialEq, Eq)]
pub struct Syllable {
    /// The character's bytes.
    pub span: Range<usize>,
    /// Its syllable in tone marks.
    pub pinyin: Box<str>,
    /// Its tone, 1 to 5, where the syllable carries one.
    pub tone: Option<u8>,
}

/// The syllables of `syllables`, in reading order, whose characters
/// `drawn` holds.
#[must_use]
pub fn syllables_over<'a>(syllables: &'a [Syllable], drawn: &Range<usize>) -> &'a [Syllable] {
    let from = syllables.partition_point(|syllable| syllable.span.end <= drawn.start);
    let to = syllables.partition_point(|syllable| syllable.span.start < drawn.end);
    &syllables[from..to.max(from)]
}

/// The syllable drawn under the character at `byte`, by a binary search
/// over `syllables` in reading order.
fn syllable_at(syllables: &[Syllable], byte: usize) -> Option<&Syllable> {
    let at = syllables.partition_point(|syllable| syllable.span.end <= byte);
    syllables
        .get(at)
        .filter(|syllable| syllable.span.contains(&byte))
}

/// Cells a character drawn over `pinyin` takes along its line: the wider
/// of the two, and the gap before the next syllable.
fn annotated_advance(glyph: char, pinyin: &str) -> u16 {
    glyph_width(glyph).max(display_width(pinyin)) + SYLLABLE_GAP
}

/// Which way the text runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Orientation {
    /// Left to right, in lines down the page.
    #[default]
    Horizontal,
    /// Top to bottom, in columns right to left.
    Vertical,
}

impl Orientation {
    /// The other one.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// A run of text placed on one line or column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedUnit {
    /// The bytes it draws, a word and any punctuation bound to it. Empty
    /// for a mark, which stands for a block that carries none.
    pub span: Range<usize>,
    /// Where its first glyph sits.
    pub start: Position,
    /// Which line or column of the page it sits on.
    pub line: u16,
    /// What it draws in place of its text, for a block that has none.
    pub stand_in: Option<StandIn<PlacedPicture>>,
}

impl PlacedUnit {
    /// The mark it draws, for a block with no text and no picture drawn.
    #[must_use]
    pub fn mark(&self) -> Option<&str> {
        self.stand_in.as_ref().and_then(StandIn::mark)
    }

    /// The picture it draws, for a picture block that can be drawn.
    #[must_use]
    pub const fn picture(&self) -> Option<&PlacedPicture> {
        match &self.stand_in {
            Some(StandIn::Picture(picture)) => Some(picture),
            _ => None,
        }
    }
}

/// What stands on the page for a block that carries no text: a mark, or
/// the picture `P` it shows where that can be drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StandIn<P> {
    /// Text standing for the block, such as a scene break's `＊`.
    Mark(Box<str>),
    /// The picture itself.
    Picture(P),
}

impl<P> StandIn<P> {
    /// The text it draws, if it is a mark.
    #[must_use]
    pub fn mark(&self) -> Option<&str> {
        match self {
            Self::Mark(mark) => Some(mark),
            Self::Picture(_) => None,
        }
    }
}

/// The cells, across and down, that the picture a book keeps at an `href`
/// takes at its natural size, where it can be drawn.
pub type Sizes<'a> = &'a dyn Fn(&str) -> Option<(f64, f64)>;

/// A picture on the page: which, and the cells it is drawn into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedPicture {
    /// Where the book keeps it.
    pub href: Box<str>,
    /// The cells it covers, at the page's own origin.
    pub area: Rect,
}

/// What one screen of text holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// In reading order.
    pub units: Vec<PlacedUnit>,
    /// The text's readings, those under the characters it holds among them,
    /// in reading order: one list that every page shares. None for a page
    /// laid out without pinyin.
    pub syllables: Arc<[Syllable]>,
}

impl Page {
    /// The bytes of the text this page draws.
    #[must_use]
    pub fn drawn(&self) -> Range<usize> {
        let first = self.units.first().map_or(0, |unit| unit.span.start);
        let last = self.units.last().map_or(0, |unit| unit.span.end);
        first..last
    }

    /// The unit `byte` falls in.
    #[must_use]
    pub fn unit_at(&self, byte: usize) -> Option<&PlacedUnit> {
        let from = self.units.partition_point(|unit| unit.span.end <= byte);
        self.units.get(from).filter(|unit| unit.span.start <= byte)
    }
}

/// A glyph, where it sits, and what it takes across.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    /// The character drawn.
    pub symbol: char,
    /// The cell its left edge sits in.
    pub position: Position,
    /// Where it came from in the text, which is what a focus and a
    /// highlight are tested against. Nothing for a mark, which stands for
    /// a block rather than for any byte of the text.
    pub byte: Option<usize>,
    /// Cells it takes across, which is two for a Chinese glyph in either
    /// orientation.
    pub width: u16,
}

impl Glyph {
    /// The cells it is drawn across, at least one even for a glyph that
    /// takes none, so it can still be pointed at.
    #[must_use]
    pub const fn cells(&self) -> Rect {
        let width = if self.width == 0 { 1 } else { self.width };
        Rect::new(self.position.x, self.position.y, width, 1)
    }
}

/// Every glyph of a page, in reading order.
#[must_use]
pub fn glyphs(text: &str, page: &Page, orientation: Orientation) -> Vec<Glyph> {
    let mut glyphs = Vec::new();
    for unit in &page.units {
        let mut position = unit.start;
        let written = drawn(text, unit.mark(), &unit.span);
        for (offset, symbol) in written.char_indices() {
            let width = glyph_width(symbol);
            let byte = unit.stand_in.is_none().then(|| unit.span.start + offset);
            if let Some(byte) = byte
                && let Some(syllable) = syllable_at(&page.syllables, byte)
            {
                push_annotated(&mut glyphs, symbol, position, byte, syllable);
                position.x += annotated_advance(symbol, &syllable.pinyin);
                continue;
            }
            glyphs.push(Glyph {
                symbol,
                position,
                byte,
                width,
            });
            match orientation {
                Orientation::Horizontal => position.x += width,
                Orientation::Vertical => position.y += 1,
            }
        }
    }
    glyphs
}

/// A character centred over the room its reading takes, and the reading
/// centred on the row below, every glyph of it standing for the
/// character's byte so whatever marks the character marks its reading.
fn push_annotated(
    glyphs: &mut Vec<Glyph>,
    symbol: char,
    at: Position,
    byte: usize,
    syllable: &Syllable,
) {
    let width = glyph_width(symbol);
    let reading = display_width(&syllable.pinyin);
    let room = width.max(reading);
    glyphs.push(Glyph {
        symbol,
        position: Position::new(at.x + (room - width) / 2, at.y),
        byte: Some(byte),
        width,
    });
    let mut under = Position::new(at.x + (room - reading) / 2, at.y + 1);
    for letter in syllable.pinyin.chars() {
        let width = glyph_width(letter);
        glyphs.push(Glyph {
            symbol: letter,
            position: under,
            byte: Some(byte),
            width,
        });
        under.x += width;
    }
}

/// The text as a document laid it out: its words, and the blocks they sit
/// in.
///
/// `words` are byte spans tiling `text` in reading order, as a document's
/// sentences give them up; `blocks` are what a chapter arrived with.
#[derive(Debug, Clone, Copy)]
pub struct Laid<'a> {
    /// Every word of the text in reading order.
    pub words: &'a [Range<usize>],
    /// The blocks they sit in, in order.
    pub blocks: &'a [Block],
    /// The readings to draw under the characters, in reading order: none
    /// for a layout without pinyin, which a vertical one always is.
    pub syllables: Option<&'a Arc<[Syllable]>>,
}

/// The pages laid so far, the one being filled, and where on it the next
/// unit goes.
#[derive(Default)]
struct Placing {
    pages: Vec<Page>,
    current: Page,
    cursor: Cursor,
}

impl Placing {
    fn turn_page(&mut self) {
        self.pages.push(std::mem::take(&mut self.current));
        self.cursor = Cursor::default();
    }

    fn finished(mut self) -> Vec<Page> {
        if !self.current.units.is_empty() {
            self.pages.push(self.current);
        }
        self.pages
    }
}

/// A text as far as it is laid out whatever the size of its pages: what is
/// placed as one, and the cells each takes along a line. Kept between two
/// sizes, so a resize only places them again.
#[derive(Debug, Default)]
pub struct Grouped {
    units: Vec<(Unit, u16)>,
    orientation: Orientation,
    syllables: Arc<[Syllable]>,
}

impl Grouped {
    /// Groups `text`, a picture block standing as itself where `sizes` has
    /// its size and as its mark where it has not.
    #[must_use]
    pub fn new(text: &str, laid: Laid<'_>, orientation: Orientation, sizes: Sizes<'_>) -> Self {
        let syllables = laid
            .syllables
            .filter(|_| orientation == Orientation::Horizontal)
            .cloned()
            .unwrap_or_default();
        // Only measured with, which no area comes into.
        let geometry = Geometry::new(Rect::ZERO, orientation, &syllables);
        let units = units(text, laid.words, laid.blocks, sizes)
            .into_iter()
            .map(|unit| {
                let extent =
                    geometry.extent(drawn(text, unit.mark(), &unit.span), unit.first_byte());
                (unit, extent)
            })
            .collect();
        Self {
            units,
            orientation,
            syllables,
        }
    }

    /// Lays `text`, the one grouped, out over pages of `area`.
    #[must_use]
    pub fn paginate(&self, text: &str, area: Rect) -> Vec<Page> {
        let geometry = Geometry::new(area, self.orientation, &self.syllables);
        if geometry.capacity == 0 || geometry.lines == 0 {
            return Vec::new();
        }

        let mut placing = Placing::default();
        for (unit, extent) in &self.units {
            if let Some(StandIn::Picture(shown)) = &unit.stand_in {
                place_picture(&geometry, &mut placing, unit.span.clone(), shown);
            } else if *extent <= geometry.capacity {
                place_text(&geometry, &mut placing, unit, *extent);
            } else {
                for (piece, extent) in geometry.cut_up(text, unit) {
                    place_text(&geometry, &mut placing, &piece, extent);
                }
            }
        }
        let mut pages = placing.finished();
        for page in &mut pages {
            page.syllables = Arc::clone(&self.syllables);
        }
        pages
    }
}

/// Groups a text and lays it out once.
#[cfg(test)]
pub fn paginate(
    text: &str,
    laid: Laid<'_>,
    area: Rect,
    orientation: Orientation,
    sizes: Sizes<'_>,
) -> Vec<Page> {
    Grouped::new(text, laid, orientation, sizes).paginate(text, area)
}

/// Places a run of text, or the mark of a block that carries none, `extent`
/// cells along, after what is already on the page.
fn place_text(geometry: &Geometry, placing: &mut Placing, unit: &Unit, extent: u16) {
    let cursor = &mut placing.cursor;
    // At a line's start there is nowhere better to go: a glyph wider than
    // the line with its reading overhangs it rather than wrapping again.
    if cursor.along > 0
        && (unit.breaks || cursor.along + lead(cursor, unit) + extent > geometry.capacity)
    {
        cursor.wrap();
    }
    // A blank line at the top of a page is a line of nothing rather than a
    // line of air around a heading.
    if unit.opens_apart && (cursor.along > 0 || cursor.line > 0) {
        cursor.wrap();
    }
    if cursor.line >= geometry.lines {
        placing.turn_page();
    }
    let cursor = &mut placing.cursor;
    cursor.along += lead(cursor, unit);
    // A mark stands for the whole block, so it stands in the middle of the
    // line it has to itself rather than at the reading edge.
    let stand_in = unit.mark().map(|mark| StandIn::Mark(mark.into()));
    if stand_in.is_some() {
        cursor.along = geometry.capacity.saturating_sub(extent) / 2;
    }
    placing.current.units.push(PlacedUnit {
        span: unit.span.clone(),
        start: geometry.position(cursor),
        line: cursor.line,
        stand_in,
    });
    cursor.along += extent;
}

/// Places a picture on lines of its own, on the next page where the lines
/// left are too few: the rest of a page is left blank rather than the
/// picture shrunk to fit it.
fn place_picture(geometry: &Geometry, placing: &mut Placing, span: Range<usize>, shown: &Shown) {
    let framed = geometry.framed(shown.natural);
    if placing.cursor.along > 0 {
        placing.cursor.wrap();
    }
    if placing.cursor.line > 0 && placing.cursor.line + framed.lines > geometry.lines {
        placing.turn_page();
    }
    let line = placing.cursor.line;
    let area = geometry.picture_area(line, framed);
    placing.current.units.push(PlacedUnit {
        span,
        start: area.as_position(),
        line,
        stand_in: Some(StandIn::Picture(PlacedPicture {
            href: shown.href.clone(),
            area,
        })),
    });
    placing.cursor.line += framed.lines;
}

#[cfg(test)]
mod tests;

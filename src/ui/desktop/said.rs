//! What a widget's buffer says: the grounds its cells cover, its runs of
//! one style, and the box-drawing cells stroked rather than set. A run
//! holds only glyphs as wide in the face as on the grid; one the face
//! draws wider or narrower stands alone at its cell.

use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::{Position, Rect};
use plurimus::ratatui_core::style::{Color as CellColor, Modifier, Style};
use unicode_width::UnicodeWidthStr;

use super::faces::{Faces, ems};
use super::strokes::is_stroked;

/// A run of cells said as one: where it starts, what it says, and how.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Run {
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) text: String,
    pub(super) style: Style,
    /// Whether it must be set as a text of its own: a glyph that does not
    /// advance as far as its cells would move what follows it on its line,
    /// and one from another face, whose ascent differs, its baseline.
    pub(super) is_alone: bool,
    /// How much narrower than the face sets it a glyph standing alone is
    /// drawn, so it keeps to its cells: their width over its advance.
    /// Nothing for a run as wide as its cells, or wider than its glyph.
    pub(super) squeeze: Option<f32>,
}

/// A cell stroked rather than set in the face.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stroked {
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) symbol: String,
    pub(super) style: Style,
}

/// A run of cells on one row whose ground is drawn in one colour.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Paper {
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) width: u16,
    pub(super) style: Style,
}

/// What a buffer says: the grounds it covers, its runs and its stroked
/// cells.
#[derive(Debug, Default)]
pub(super) struct Said {
    pub(super) papers: Vec<Paper>,
    pub(super) runs: Vec<Run>,
    pub(super) stroked: Vec<Stroked>,
}

/// What a scratch buffer is filled with before a widget renders into it:
/// a cell still holding it is one the widget left alone, which shows what
/// is beneath, where a cell it cleared covers it. A private-use glyph one
/// cell wide, which no widget draws; a control character would trip
/// ratatui's width checks.
pub(super) const UNTOUCHED: &str = "\u{E000}";

/// A cell of a buffer, where it is relative to the buffer's corner.
struct Cell<'a> {
    x: u16,
    y: u16,
    symbol: &'a str,
    style: Style,
}

/// What decides a cell's ground: two cells with the same paint one paper.
fn ground_of(style: Style) -> (Option<CellColor>, Option<CellColor>) {
    if style.add_modifier.contains(Modifier::REVERSED) {
        (None, Some(style.fg.unwrap_or(CellColor::Reset)))
    } else {
        (style.bg, None)
    }
}

impl Said {
    /// Lays `width` cells of `style`'s ground, onto the paper before them
    /// where it is the same.
    fn cover(&mut self, cell: &Cell, width: u16) {
        if let Some(paper) = self.papers.last_mut()
            && paper.y == cell.y
            && paper.x + paper.width == cell.x
            && ground_of(paper.style) == ground_of(cell.style)
        {
            paper.width += width;
            return;
        }
        self.papers.push(Paper {
            x: cell.x,
            y: cell.y,
            width,
            style: cell.style,
        });
    }

    /// Takes `cell`, which no run took: a stroke for a box glyph, a run of
    /// its own for a glyph not as wide in `faces` as on the grid, and
    /// otherwise a run the next cells may join.
    fn start(&mut self, cell: &Cell, width: usize, faces: &Faces) -> Option<Run> {
        if is_stroked(cell.symbol) {
            self.stroked.push(Stroked {
                x: cell.x,
                y: cell.y,
                symbol: cell.symbol.to_owned(),
                style: cell.style,
            });
            return None;
        }
        let mut run = Run {
            x: cell.x,
            y: cell.y,
            text: cell.symbol.to_owned(),
            style: cell.style,
            is_alone: !faces.is_chosen(cell.symbol),
            squeeze: None,
        };
        if faces.fits(cell.symbol, width) {
            return Some(run);
        }
        run.is_alone = true;
        run.squeeze = (faces.advance(cell.symbol))
            .map(|advance| ems(width) / advance)
            .filter(|squeeze| *squeeze < 1.0);
        self.runs.push(run);
        None
    }
}

/// Whether a cell shows only what is beneath: untouched, and given no
/// ground of its own.
fn is_clear(symbol: &str, style: Style) -> bool {
    symbol == UNTOUCHED && style.bg.is_none_or(|bg| bg == CellColor::Reset)
}

/// What `buffer`, filled with [`UNTOUCHED`] before a widget rendered into
/// it, says, each position relative to its area's corner, set in `faces`.
/// The cells of `pictured`, which a picture covers, say nothing.
pub(super) fn said(buffer: &Buffer, pictured: &[Rect], faces: &Faces) -> Said {
    let area = buffer.area;
    let mut said = Said::default();
    for row in 0..area.height {
        let mut open: Option<Run> = None;
        let mut column = 0;
        while column < area.width {
            let found = &buffer[(area.x + column, area.y + row)];
            let cell = Cell {
                x: column,
                y: row,
                symbol: found.symbol(),
                style: found.style(),
            };
            let width = cell.symbol.width().max(1);
            let step = u16::try_from(width).unwrap_or(1);
            let is_pictured =
                (pictured.iter()).any(|area| area.contains(Position::new(column, row)));
            if is_pictured || is_clear(cell.symbol, cell.style) {
                said.runs.extend(open.take());
                column += step;
                continue;
            }
            said.cover(&cell, step);
            let is_glyph = cell.symbol != UNTOUCHED && !cell.symbol.trim().is_empty();
            let joins = open
                .as_ref()
                .is_some_and(|run| run.style == cell.style && faces.fits(cell.symbol, width))
                && cell.symbol != UNTOUCHED;
            if joins {
                let run = open.as_mut().expect("joined");
                run.text.push_str(cell.symbol);
                run.is_alone |= !faces.is_chosen(cell.symbol);
            } else {
                said.runs.extend(open.take());
                if is_glyph {
                    open = said.start(&cell, width, faces);
                }
            }
            column += step;
        }
        said.runs.extend(open);
    }
    for run in &mut said.runs {
        run.text.truncate(run.text.trim_end().len());
    }
    said
}

#[cfg(test)]
mod tests {
    use plurimus::ratatui_core::buffer::Cell as BufferCell;

    use super::*;

    /// A buffer of `width` by `rows`, untouched but for `drawn`, each a
    /// string set at a cell in a style.
    fn drawn(width: u16, rows: u16, drawn: &[(u16, u16, &str, Style)]) -> Buffer {
        let mut buffer = Buffer::filled(Rect::new(3, 5, width, rows), BufferCell::new(UNTOUCHED));
        for (x, y, text, style) in drawn {
            buffer.set_string(3 + x, 5 + y, text, *style);
        }
        buffer
    }

    fn texts(said: &Said) -> Vec<(u16, u16, &str)> {
        (said.runs.iter())
            .map(|run| (run.x, run.y, run.text.as_str()))
            .collect()
    }

    #[test]
    fn a_style_is_one_run_from_the_buffer_s_corner_with_its_trailing_blanks_dropped() {
        let plain = Style::new();
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let buffer = drawn(12, 2, &[(0, 0, "今天 ok  ", plain), (1, 1, "jīn", bold)]);

        let said = said(&buffer, &[], &Faces::default());

        assert_eq!(texts(&said), [(0, 0, "今天 ok"), (1, 1, "jīn")]);
        assert!(said.runs[1].style.add_modifier.contains(Modifier::BOLD));
    }

    /// An arrow, a whole em in either face on a one-cell grid, is drawn half
    /// as wide; the letters beside it are not.
    #[test]
    fn a_whole_em_symbol_is_squeezed_into_its_cell() {
        let said = said(
            &drawn(4, 1, &[(0, 0, "a→b", Style::new())]),
            &[],
            &Faces::default(),
        );

        assert_eq!(texts(&said), [(0, 0, "a"), (1, 0, "→"), (2, 0, "b")]);
        let squeezes: Vec<_> = said.runs.iter().map(|run| run.squeeze).collect();
        assert!(
            squeezes[0].is_none() && squeezes[2].is_none(),
            "{squeezes:?}"
        );
        let arrow = squeezes[1].expect("the arrow is squeezed");
        assert!((arrow - 0.5).abs() < 0.001, "{arrow}");
    }

    /// 🔊 and ☕ are drawn from the symbols, which set neither two cells
    /// wide; 天, from the face, is.
    #[test]
    fn a_wide_glyph_from_the_symbols_stands_alone() {
        let buffer = drawn(11, 1, &[(0, 0, "天🔊 ok☕天", Style::new())]);
        let said = said(&buffer, &[], &Faces::default());

        assert_eq!(
            texts(&said),
            [
                (0, 0, "天"),
                (2, 0, "🔊"),
                (5, 0, "ok"),
                (7, 0, "☕"),
                (9, 0, "天")
            ]
        );
    }

    /// What may join its row's text: not a glyph off the grid, nor one the
    /// chosen face lacks, 乊 being only in the other.
    #[test]
    fn a_run_from_another_face_stands_alone() {
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let buffer = drawn(
            14,
            1,
            &[
                (0, 0, "今天  ", bold),
                (6, 0, "乊天", Style::new()),
                (10, 0, "→", bold),
            ],
        );
        let said = said(&buffer, &[], &Faces::default());

        let runs: Vec<_> = (said.runs.iter())
            .map(|run| (run.text.as_str(), run.is_alone))
            .collect();
        assert_eq!(runs, [("今天", false), ("乊天", true), ("→", true)]);
    }

    #[test]
    fn box_drawing_is_stroked_and_breaks_the_run() {
        let said = said(
            &drawn(5, 1, &[(0, 0, "a─b", Style::new())]),
            &[],
            &Faces::default(),
        );

        assert_eq!(texts(&said), [(0, 0, "a"), (2, 0, "b")]);
        let stroked: Vec<_> = (said.stroked.iter())
            .map(|cell| (cell.x, cell.symbol.as_str()))
            .collect();
        assert_eq!(stroked, [(1, "─")]);
    }

    /// A cell the widget cleared hides what is beneath it, and one it left
    /// alone shows it; two grounds are two papers.
    #[test]
    fn only_the_cells_a_widget_drew_are_papered() {
        let ground = Style::new().bg(CellColor::Blue);
        let buffer = drawn(8, 1, &[(1, 0, "  ", Style::new()), (4, 0, "x ", ground)]);

        let said = said(&buffer, &[], &Faces::default());

        let papers: Vec<_> = (said.papers.iter())
            .map(|paper| (paper.x, paper.width, paper.style.bg))
            .collect();
        let unset = Some(CellColor::Reset);
        assert_eq!(papers, [(1, 2, unset), (4, 2, Some(CellColor::Blue))]);
        assert_eq!(texts(&said), [(4, 0, "x")]);
    }

    /// The cells a picture covers say nothing, whatever the widget drew
    /// there: the picture is drawn over them instead.
    #[test]
    fn a_picture_s_cells_say_nothing() {
        let half = Style::new().fg(CellColor::Red).bg(CellColor::Blue);
        let buffer = drawn(6, 2, &[(0, 0, "a▀▀b", half), (0, 1, "c▀▀d", half)]);

        let said = said(&buffer, &[Rect::new(1, 0, 2, 2)], &Faces::default());

        assert_eq!(
            texts(&said),
            [(0, 0, "a"), (3, 0, "b"), (0, 1, "c"), (3, 1, "d")]
        );
        assert_eq!(said.stroked, []);
        assert!(said.papers.iter().all(|paper| paper.x != 1 && paper.x != 2));
    }
}

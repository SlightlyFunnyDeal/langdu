//! The halves of characters a page's canvas would leave behind. A Chinese
//! character is two cells wide, and one drawn over the first half of another
//! leaves its second: a terminal blanks that by itself, so ratatui asks for
//! nothing, and a canvas keeps it.

use plurimus::ratatui_core::buffer::{Buffer, CellDiffOption, CellWidth};

/// Has `frame` draw again each cell of its own that a wide character of
/// `before`, the frame drawn last, reached into.
pub fn draw_halves_again(before: &Buffer, frame: &mut Buffer) {
    if before.area != frame.area {
        return;
    }
    let width = usize::from(frame.area.width).max(1);
    let rows = (before.content.chunks(width)).zip(frame.content.chunks_mut(width));
    for (was, row) in rows {
        let mut at = usize::from(row[0].cell_width().max(1));
        while at < row.len() {
            if was[at - 1].cell_width() > 1 {
                row[at].set_diff_option(CellDiffOption::AlwaysUpdate);
            }
            at += usize::from(row[at].cell_width().max(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use plurimus::ratatui_core::buffer::Buffer;

    use super::draw_halves_again;

    /// The columns drawn on the way from the line `was` to the line `is`.
    fn drawn(was: &str, is: &str) -> Vec<u16> {
        let before = Buffer::with_lines([was]);
        let mut frame = Buffer::with_lines([is]);
        draw_halves_again(&before, &mut frame);
        before.diff_iter(&frame).map(|(x, ..)| x).collect()
    }

    /// A character drawn one column over leaves the end of the one it
    /// covers, which is a blank before and after; nothing else is drawn that
    /// had no need to be.
    #[test]
    fn the_half_a_character_leaves_is_drawn_again() {
        assert_eq!(drawn("a信  b", "化   b"), [0, 2]);
        assert_eq!(drawn("信 a ", "b  a "), [0, 1]);
        assert_eq!(drawn("信化a", "信化a"), [0; 0]);
        assert_eq!(drawn("信化a", "讀化b"), [0, 4]);
    }

    /// The ends of a line hold no half of another line's character, and a
    /// frame of another size is drawn whole.
    #[test]
    fn a_line_starts_and_a_frame_grows_with_nothing_left() {
        let before = Buffer::with_lines(["a信", "bcd"]);
        for lines in [["a信", " cd"], ["   ", "bcd"]] {
            let mut frame = Buffer::with_lines(lines);
            draw_halves_again(&before, &mut frame);
            let drawn = before.diff_iter(&frame).count();
            assert_eq!(drawn, if lines[0] == "a信" { 1 } else { 3 }, "{lines:?}");
        }
        draw_halves_again(&before, &mut Buffer::with_lines(["a"]));
    }
}

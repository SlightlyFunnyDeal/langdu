//! Folding a line to a width, for the two things drawn over the page that
//! carry prose: what a word means, and what a sentence says in English.
//!
//! At a space where there is one and inside the run where there is not,
//! since a Chinese definition offers none.

use crate::ui::text::display_width;

/// Breaks each line to `width` cells: at a space where there is one, and
/// inside the run where there is not, since a Chinese definition offers
/// none.
pub fn wrapped(lines: &[String], width: u16) -> Vec<String> {
    let mut wrapped = Vec::new();
    for line in lines {
        if line.is_empty() {
            wrapped.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in line.split(' ') {
            if !current.is_empty() && display_width(&current) + 1 + display_width(word) > width {
                wrapped.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            for piece in split_to_width(word, width) {
                if !current.is_empty() && display_width(&current) + display_width(&piece) > width {
                    wrapped.push(std::mem::take(&mut current));
                }
                current.push_str(&piece);
            }
        }
        wrapped.push(current);
    }
    wrapped
}

/// Cuts a run with nowhere to break into pieces that fit.
fn split_to_width(word: &str, width: u16) -> Vec<String> {
    if display_width(word) <= width {
        return vec![word.to_owned()];
    }
    let mut pieces = Vec::new();
    let mut piece = String::new();
    for glyph in word.chars() {
        if display_width(&piece) + display_width(glyph.encode_utf8(&mut [0u8; 4])) > width {
            pieces.push(std::mem::take(&mut piece));
        }
        piece.push(glyph);
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::{display_width, wrapped};

    /// A single sense can run to hundreds of characters, which has to fold
    /// into the box rather than being cut off at its edge.
    #[test]
    fn a_long_definition_wraps_rather_than_being_clipped() {
        let lines = wrapped(
            &[
                "1. a definition long enough that it cannot possibly fit inside one line of a popup"
                    .to_owned(),
            ],
            30,
        );

        assert!(lines.len() > 1, "{lines:?}");
        assert!(lines.iter().all(|line| display_width(line) <= 30));
        assert!(lines.join(" ").contains("cannot possibly fit"));
    }

    /// A run with no spaces in it, which is every Chinese definition.
    #[test]
    fn a_run_with_nowhere_to_break_is_broken_anyway() {
        let lines = wrapped(&["今天天氣很好你好世界朗讀中文北京".to_owned()], 10);

        assert!(lines.len() > 1, "{lines:?}");
        assert!(lines.iter().all(|line| display_width(line) <= 10));
        assert_eq!(lines.concat(), "今天天氣很好你好世界朗讀中文北京");
    }
}

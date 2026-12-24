//! Measuring text in cells, and cutting it to fit: what the page's layout
//! reserves for a glyph and what every line of the chrome is fitted with.

use unicode_width::UnicodeWidthChar;

/// Cells `text` takes across a line.
///
/// Summed a character at a time rather than over the string, so what is
/// reserved here is exactly what
/// [`glyphs`](crate::ui::reading::layout::glyphs) advances by when it places
/// them.
#[must_use]
pub fn display_width(text: &str) -> u16 {
    text.chars().map(glyph_width).fold(0, u16::saturating_add)
}

/// `text` followed by spaces out to `cols` cells.
#[must_use]
pub fn padded(text: &str, cols: u16) -> String {
    let pad = usize::from(cols.saturating_sub(display_width(text)));
    format!("{text}{}", " ".repeat(pad))
}

/// As much of `text` as fits in `width` cells, cut between glyphs.
///
/// Measured the way [`display_width`] measures, so what is kept is what
/// the presenter will draw in the room reserved for it.
#[must_use]
pub fn truncated(text: &str, width: u16) -> &str {
    let mut taken = 0;
    let end = text
        .char_indices()
        .find(|(_, glyph)| {
            taken += glyph_width(*glyph);
            taken > width
        })
        .map_or(text.len(), |(at, _)| at);
    &text[..end]
}

/// As much of the end of `text` as fits in `width` cells.
fn truncated_start(text: &str, width: u16) -> &str {
    let mut taken = 0;
    let start = text
        .char_indices()
        .rev()
        .take_while(|(_, glyph)| {
            taken += glyph_width(*glyph);
            taken <= width
        })
        .last()
        .map_or(text.len(), |(at, _)| at);
    &text[start..]
}

/// `text` cut to `width` cells in its middle, the one cell there saying it
/// was cut, so two texts told apart only at their ends still read apart.
#[must_use]
pub fn clipped_middle(text: &str, width: u16) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    if width < display_width(ELLIPSIS) {
        return String::new();
    }
    let room = width - display_width(ELLIPSIS);
    let tail = truncated_start(text, room / 2);
    let head = truncated(text, room - display_width(tail));
    format!("{head}{ELLIPSIS}{tail}")
}

/// `text` cut to `width` cells at its end, the last cell saying it was
/// cut.
#[must_use]
pub fn clipped_end(text: &str, width: u16) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    if width < display_width(ELLIPSIS) {
        return String::new();
    }
    let kept = truncated(text, width - display_width(ELLIPSIS)).trim_end();
    format!("{kept}{ELLIPSIS}")
}

/// `text` cut to `width` cells at its start, the first cell saying it was
/// cut.
#[must_use]
pub fn clipped_start(text: &str, width: u16) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    if width < display_width(ELLIPSIS) {
        return String::new();
    }
    let kept = truncated_start(text, width - display_width(ELLIPSIS)).trim_start();
    format!("{ELLIPSIS}{kept}")
}

/// `bytes` as a download's size is read, to the nearest of a unit: a decimal
/// only of gigabytes, and never less than a kilobyte.
#[must_use]
pub fn byte_size(bytes: u64) -> String {
    const KILO: u64 = 1_000;
    const MEGA: u64 = 1_000 * KILO;
    const GIGA: u64 = 1_000 * MEGA;
    let nearest = |unit: u64| bytes.saturating_add(unit / 2) / unit;
    match bytes {
        0..MEGA => format!("{} KB", nearest(KILO).max(1)),
        MEGA..GIGA => format!("{} MB", nearest(MEGA)),
        _ => {
            let tenths = nearest(GIGA / 10);
            format!("{}.{} GB", tenths / 10, tenths % 10)
        }
    }
}

/// What stands in a text for what was cut from it.
pub(crate) const ELLIPSIS: &str = "…";

/// Cells one glyph takes across: two for a wide one, nothing for one that
/// takes none.
pub(crate) fn glyph_width(glyph: char) -> u16 {
    glyph.width().unwrap_or(0) as u16
}

#[cfg(test)]
mod tests {
    use super::{byte_size, clipped_end, clipped_middle, clipped_start, display_width};

    /// A title cut in its middle keeps both ends, measured in cells so a
    /// wide glyph is never split.
    #[test]
    fn a_text_cut_in_its_middle_keeps_both_ends() {
        assert_eq!(clipped_middle("plan-2031.toml", 14), "plan-2031.toml");
        assert_eq!(clipped_middle("plan-2031.toml", 9), "plan…toml");
        assert_eq!(clipped_middle("傾城之戀第一章", 7), "傾城…章");
        assert_eq!(clipped_middle("傾城之戀第一章", 0), "");
    }

    /// A text with no end mark or line break in it is one sentence, however
    /// long, and wider than any row can count.
    #[test]
    fn a_text_wider_than_a_row_can_be_is_still_cut() {
        let endless = "佛".repeat(40_000);

        assert_eq!(display_width(&endless), u16::MAX);
        assert_eq!(clipped_start(&endless, 5), "…佛佛");
        assert_eq!(clipped_end(&endless, 5), "佛佛…");
    }

    #[test]
    fn a_text_cut_at_its_start_keeps_its_end() {
        assert_eq!(clipped_start("傾城之戀", 8), "傾城之戀");
        assert_eq!(clipped_start("傾城之戀", 7), "…城之戀");
        assert_eq!(clipped_start("傾城之戀", 6), "…之戀");
        assert_eq!(clipped_start("傾城之戀", 1), "…");
        assert_eq!(clipped_start("傾城之戀", 0), "");
    }

    #[test]
    fn a_size_is_read_in_its_own_unit() {
        assert_eq!(byte_size(1), "1 KB");
        assert_eq!(byte_size(23_400), "23 KB");
        assert_eq!(byte_size(388_200_001), "388 MB");
        assert_eq!(byte_size(999_999_999), "1000 MB");
        assert_eq!(byte_size(2_460_000_000), "2.5 GB");
    }
}

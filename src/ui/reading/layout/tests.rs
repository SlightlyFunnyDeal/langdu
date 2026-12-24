use std::sync::Arc;

use plurimus::ratatui_core::layout::{Position, Rect};

use crate::reader::Block;

use super::{
    Glyph, Laid, Orientation, Page, PlacedPicture, PlacedUnit, Range, Sizes, Syllable, glyphs,
    paginate,
};
use crate::ui::reading::state::Reading;
use crate::ui::test_harness::fixture_reader;

/// A page is laid out at its own origin and the widget drawing it
/// offsets the whole, so a page moved down the screen is the same page
/// rather than one drawn twice as far down.
#[test]
fn a_page_is_laid_out_at_its_own_origin() {
    let text = "今天天氣";
    let words = [0..6, 6..12];

    let at_origin = paginate(
        text,
        plain(&words),
        Rect::new(0, 0, 20, 4),
        Orientation::Horizontal,
        &|_| None,
    );
    let moved = paginate(
        text,
        plain(&words),
        Rect::new(3, 1, 20, 4),
        Orientation::Horizontal,
        &|_| None,
    );

    assert_eq!(at_origin[0].units[0].start, Position::new(0, 0));
    assert_eq!(moved[0].units[0].start, at_origin[0].units[0].start);
}

/// Words with no layout of their own, for a test about placement
/// rather than about blocks.
fn plain(words: &[Range<usize>]) -> Laid<'_> {
    Laid {
        words,
        blocks: &[],
        syllables: None,
    }
}

/// Lays a text out the way the app does, through the segmenter that
/// decides where a word ends.
fn pages(text: &str, width: u16, height: u16, orientation: Orientation) -> Vec<Page> {
    let mut reading = Reading::new(fixture_reader());
    reading.open(text.to_owned());
    paginate(
        reading.document().text(),
        reading.laid(),
        Rect::new(0, 0, width, height),
        orientation,
        &|_| None,
    )
}

/// What each line of a page holds, in reading order.
fn lines(text: &str, page: &Page) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for unit in &page.units {
        let line = usize::from(unit.line);
        if lines.len() <= line {
            lines.resize(line + 1, String::new());
        }
        lines[line].push_str(&text[unit.span.clone()]);
    }
    lines
}

#[test]
fn a_line_breaks_between_words() {
    let text = "今天天氣很好";
    let laid_out = pages(text, 8, 4, Orientation::Horizontal);

    assert_eq!(lines(text, &laid_out[0]), ["今天天氣", "很好"]);
}

#[test]
fn a_line_does_not_begin_with_closing_punctuation() {
    // 「好」 ends exactly at the line's width, so the full stop after it
    // would begin the next line if nothing bound the two together.
    let text = "今天天氣很好。你好";
    let laid_out = pages(text, 12, 4, Orientation::Horizontal);

    for line in lines(text, &laid_out[0]) {
        assert!(
            !line.starts_with('。'),
            "line began with a full stop: {line}"
        );
    }
}

#[test]
fn a_line_does_not_end_with_opening_punctuation() {
    let text = "好「你好」";
    let laid_out = pages(text, 4, 4, Orientation::Horizontal);

    for line in lines(text, &laid_out[0]) {
        assert!(!line.ends_with('「'), "line ended with a bracket: {line}");
    }
}

#[test]
fn a_newline_starts_a_line_of_its_own() {
    let text = "你好\n世界";
    let laid_out = pages(text, 20, 4, Orientation::Horizontal);

    assert_eq!(lines(text, &laid_out[0]), ["你好", "世界"]);
}

#[test]
fn a_word_wider_than_a_line_is_cut_rather_than_lost() {
    let text = "abcdefghij";
    let laid_out = pages(text, 4, 4, Orientation::Horizontal);
    let drawn: String = lines(text, &laid_out[0]).concat();

    assert_eq!(drawn, text);
    assert!(laid_out[0].units.iter().all(|unit| unit.span.len() <= 4));
}

#[test]
fn a_full_page_spills_into_the_next() {
    let text = "今天天氣很好";
    let laid_out = pages(text, 4, 2, Orientation::Horizontal);

    assert_eq!(laid_out.len(), 2);
    assert_eq!(lines(text, &laid_out[0]), ["今天", "天氣"]);
    assert_eq!(lines(text, &laid_out[1]), ["很好"]);
}

#[test]
fn columns_run_right_to_left() {
    let text = "今天天氣很好";
    let laid_out = pages(text, 9, 2, Orientation::Vertical);
    let page = &laid_out[0];

    assert_eq!(lines(text, page), ["今天", "天氣", "很好"]);
    let mut column_starts: Vec<u16> = page.units.iter().map(|unit| unit.start.x).collect();
    column_starts.dedup();
    assert_eq!(column_starts, [7, 4, 1]);
}

#[test]
fn a_column_holds_as_many_glyphs_as_the_page_is_tall() {
    let text = "今天天氣很好";
    let laid_out = pages(text, 6, 4, Orientation::Vertical);

    assert_eq!(lines(text, &laid_out[0]), ["今天天氣", "很好"]);
}

#[test]
fn every_glyph_of_the_text_is_placed_once() {
    let text = "今天天氣很好。你好，世界。";
    let laid_out = pages(text, 10, 3, Orientation::Horizontal);

    let placed: String = laid_out
        .iter()
        .flat_map(|page| &page.units)
        .map(|unit| &text[unit.span.clone()])
        .collect();

    assert_eq!(placed, text);
}

#[test]
fn an_area_with_no_room_lays_nothing_out() {
    assert_eq!(pages("你好", 0, 4, Orientation::Horizontal), []);
    assert_eq!(pages("你好", 2, 0, Orientation::Vertical), []);
}

/// A paragraph of `今天天氣`, the picture at `href`, then `你好`.
fn around_a_picture(href: &str) -> (&'static str, [Range<usize>; 3], Vec<Block>) {
    let blocks = vec![
        Block::paragraph(0..12),
        Block::image(12..12, href, "封面"),
        Block::paragraph(12..18),
    ];
    ("今天天氣你好", [0..6, 6..12, 12..18], blocks)
}

/// The pages of [`around_a_picture`], the picture `natural` pixels in size.
fn pictured(natural: (u32, u32), area: Rect, orientation: Orientation) -> Vec<Page> {
    let (text, words, blocks) = around_a_picture("plate.png");
    let laid = Laid {
        words: &words,
        blocks: &blocks,
        syllables: None,
    };
    paginate(text, laid, area, orientation, &|href| {
        (href == "plate.png").then_some(natural)
    })
}

fn picture_on(page: &Page) -> Option<&PlacedPicture> {
    page.units.iter().find_map(PlacedUnit::picture)
}

/// A small picture is drawn at its size as stored, 8 pixels to a cell
/// across and 16 down, centred on lines of its own, and the text resumes
/// under it.
#[test]
fn a_small_picture_keeps_its_size_and_the_text_resumes_under_it() {
    let pages = pictured((80, 48), Rect::new(0, 0, 40, 10), Orientation::Horizontal);

    let picture = picture_on(&pages[0]).expect("the picture is placed");
    assert_eq!(picture.area, Rect::new(15, 1, 10, 3));
    let after = pages[0].units.last().expect("the text after it");
    assert_eq!(after.start, Position::new(0, 4));
}

/// A picture larger than the page is shrunk to it with its shape kept: a
/// square drawn twice as many cells across as down, since a cell is twice
/// as tall as it is wide.
#[test]
fn a_large_picture_is_shrunk_to_the_page_keeping_its_shape() {
    let pages = pictured(
        (1600, 1600),
        Rect::new(0, 0, 40, 10),
        Orientation::Horizontal,
    );

    let picture = pages
        .iter()
        .find_map(picture_on)
        .expect("the picture is placed");
    assert_eq!((picture.area.width, picture.area.height), (20, 10));
}

/// A picture that does not fit in the lines left goes to the next page,
/// the rest of this one left blank rather than the picture shrunk.
#[test]
fn a_picture_that_does_not_fit_starts_the_next_page() {
    let pages = pictured((80, 160), Rect::new(0, 0, 40, 10), Orientation::Horizontal);

    assert!(picture_on(&pages[0]).is_none(), "{:?}", pages[0]);
    let picture = picture_on(&pages[1]).expect("the picture is placed");
    assert_eq!(picture.area, Rect::new(15, 0, 10, 10));
}

/// In vertical text a picture takes whole columns, right to left after
/// the column before it, and stands in the middle of their height.
#[test]
fn a_vertical_picture_takes_whole_columns_in_reading_order() {
    let pages = pictured((48, 48), Rect::new(0, 0, 30, 20), Orientation::Vertical);

    let picture = picture_on(&pages[0]).expect("the picture is placed");
    assert_eq!(picture.area, Rect::new(21, 8, 6, 3));
    let after = pages[0].units.last().expect("the text after it");
    assert_eq!(after.line, 3, "two columns taken after the first");
}

/// Where no picture can be drawn the layout is what it always was: the
/// mark, with what the markup says the picture shows.
#[test]
fn a_picture_that_cannot_be_drawn_is_still_its_mark() {
    let (text, words, blocks) = around_a_picture("missing.png");
    let elsewhere = |href: &str| (href == "plate.png").then_some((80, 48));
    let sizes: [Sizes<'_>; 2] = [&|_| None, &elsewhere];
    for sizes in sizes {
        let laid = Laid {
            words: &words,
            blocks: &blocks,
            syllables: None,
        };
        let area = Rect::new(0, 0, 40, 10);
        let pages = paginate(text, laid, area, Orientation::Horizontal, sizes);

        assert!(picture_on(&pages[0]).is_none());
        let marked = pages[0].units.iter().find_map(PlacedUnit::mark);
        assert_eq!(marked, Some("〔圖〕封面"));
    }
}

/// 今天天氣, each character read: a syllable for every character.
fn read_weather() -> Arc<[Syllable]> {
    ["jīn", "tiān", "tiān", "qì"]
        .iter()
        .enumerate()
        .map(|(index, pinyin)| Syllable {
            span: index * 3..index * 3 + 3,
            pinyin: (*pinyin).into(),
            tone: None,
        })
        .collect()
}

/// Where each glyph standing for `byte` sits.
fn drawn_for(glyphs: &[Glyph], byte: usize) -> Vec<(char, u16, u16)> {
    glyphs
        .iter()
        .filter(|glyph| glyph.byte == Some(byte))
        .map(|glyph| (glyph.symbol, glyph.position.x, glyph.position.y))
        .collect()
}

/// With pinyin, a character takes the room its syllable needs and a gap,
/// sits centred over it, and its syllable is drawn on the row below,
/// standing for the character so whatever marks one marks the other.
#[test]
fn a_character_is_spread_over_its_syllable_drawn_beneath_it() {
    let text = "今天天氣";
    let words = [0..6, 6..12];
    let syllables = read_weather();
    let laid = Laid {
        syllables: Some(&syllables),
        ..plain(&words)
    };

    let pages = paginate(
        text,
        laid,
        Rect::new(0, 0, 40, 4),
        Orientation::Horizontal,
        &|_| None,
    );
    let drawn = glyphs(text, &pages[0], Orientation::Horizontal);

    assert_eq!(
        drawn_for(&drawn, 0),
        [('今', 0, 0), ('j', 0, 1), ('ī', 1, 1), ('n', 2, 1)]
    );
    assert_eq!(drawn_for(&drawn, 3)[0], ('天', 5, 0));
    assert_eq!(drawn_for(&drawn, 3)[1], ('t', 4, 1));
    assert_eq!(
        drawn_for(&drawn, 9),
        [('氣', 14, 0), ('q', 14, 1), ('ì', 15, 1)]
    );
}

/// A line with readings under it takes two rows, so the next line starts
/// two rows down and a page holds half as many.
#[test]
fn a_line_with_pinyin_takes_two_rows() {
    let text = "今天天氣";
    let words = [0..6, 6..12];
    let syllables = read_weather();
    let laid = Laid {
        syllables: Some(&syllables),
        ..plain(&words)
    };

    let pages = paginate(
        text,
        laid,
        Rect::new(0, 0, 10, 4),
        Orientation::Horizontal,
        &|_| None,
    );

    assert_eq!(pages.len(), 1, "two lines fit four rows");
    assert_eq!(pages[0].units[1].start, Position::new(0, 2));
    assert_eq!(pages[0].units[1].line, 1);
}

/// A chapter's readings run to tens of thousands, so a page points at them
/// rather than being given a copy at every layout.
#[test]
fn every_page_shares_one_list_of_readings() {
    let words = [0..6, 6..12];
    let syllables = read_weather();
    let laid = Laid {
        syllables: Some(&syllables),
        ..plain(&words)
    };

    let area = Rect::new(0, 0, 10, 2);
    let pages = paginate("今天天氣", laid, area, Orientation::Horizontal, &|_| {
        None
    });

    assert_eq!(pages.len(), 2, "one line a page");
    assert!(
        pages
            .iter()
            .all(|page| Arc::ptr_eq(&page.syllables, &syllables))
    );
}

/// Columns carry no readings: vertical text ignores them.
#[test]
fn vertical_text_is_laid_out_without_pinyin() {
    let text = "今天天氣";
    let words = [0..6, 6..12];
    let syllables = read_weather();
    let laid = Laid {
        syllables: Some(&syllables),
        ..plain(&words)
    };

    let pages = paginate(
        text,
        laid,
        Rect::new(0, 0, 20, 10),
        Orientation::Vertical,
        &|_| None,
    );

    assert_eq!(*pages[0].syllables, []);
    assert_eq!(
        paginate(
            text,
            plain(&words),
            Rect::new(0, 0, 20, 10),
            Orientation::Vertical,
            &|_| None
        ),
        pages
    );
}

/// A character whose reading is wider than the whole line still takes a
/// line of its own, rather than cutting nothing and cutting forever.
#[test]
fn a_reading_wider_than_the_line_still_takes_a_line() {
    let text = "今天天氣";
    let whole = 0..text.len();
    let words = [whole];
    let syllables = read_weather();
    let laid = Laid {
        syllables: Some(&syllables),
        ..plain(&words)
    };

    let pages = paginate(
        text,
        laid,
        Rect::new(0, 0, 3, 8),
        Orientation::Horizontal,
        &|_| None,
    );

    let lines: Vec<u16> = pages
        .iter()
        .flat_map(|page| &page.units)
        .map(|unit| unit.line)
        .collect();
    assert_eq!(lines, [0, 1, 2, 3], "one character a line");
}

/// An area too short for a line with its pinyin, or too narrow for any
/// glyph, still lays out rather than looping without progress.
#[test]
fn a_cramped_area_with_pinyin_still_lays_out() {
    let text = "今天天氣";
    let whole = 0..text.len();
    let words = [whole];
    let syllables = read_weather();
    let laid = Laid {
        syllables: Some(&syllables),
        ..plain(&words)
    };

    for area in [
        Rect::new(0, 0, 10, 1),
        Rect::new(0, 0, 1, 8),
        Rect::new(0, 0, 0, 0),
    ] {
        let pages = paginate(text, laid, area, Orientation::Horizontal, &|_| None);
        assert!(
            pages.len() <= text.chars().count() + 1,
            "{area:?}: {}",
            pages.len()
        );
    }
}

/// Layout asks for each glyph's syllable in reading order, twice over, and
/// a glyph asked for behind the last is still found, by a search rather
/// than a walk that has already passed it.
#[test]
fn a_syllable_asked_for_out_of_order_is_still_found() {
    let syllables = read_weather();
    let geometry =
        super::Geometry::new(Rect::new(0, 0, 40, 4), Orientation::Horizontal, &syllables);
    // jīn 3 + 1, tiān 4 + 1, qì 2 + 1, each the wider of the two plus the gap.
    assert_eq!(geometry.extent("天氣", Some(6)), 8);
    assert_eq!(geometry.extent("今", Some(0)), 4);
    assert_eq!(geometry.extent("天天", Some(3)), 10);
    assert_eq!(geometry.extent("今天天氣", Some(0)), 17);
    assert_eq!(geometry.extent("氣", Some(9)), 3);
}

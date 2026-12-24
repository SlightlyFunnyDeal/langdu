//! The card's text under its heading: the blank row below it, and paging
//! through more of it than the card shows.

use std::sync::Arc;

use super::*;
use crate::dictionary::{CEDICT, Dictionary};
use crate::reader::Reader;

/// A reader of 短, a word of one sense, and 長, one of fifty, each sense a
/// line: more than two views of the card.
fn long_entry_app(text: &str) -> App {
    let senses: Vec<String> = (1..=50).map(|sense| format!("sense {sense}/")).collect();
    let senses = senses.concat();
    let cedict = format!("短 短 [duan3] /short/\n長 长 [chang2] /{senses}\n");
    let cedict = Dictionary::from_cedict(cedict.as_bytes(), CEDICT).expect("it parses");
    let mut app = headless_app_over(
        Arc::new(Reader::gathered(0, true, [(0, cedict)]).expect("CC-CEDICT arrived")),
        None,
        fixture_session(None),
    );
    read_text(&mut app, text);
    open_popup(&mut app);
    app
}

/// The rows of the open card between the rule under its heading and its
/// bottom border.
fn text_rows(app: &mut App) -> Vec<String> {
    let card = popup(app).expect("the card stands");
    (card.top() + 3..card.bottom() - 1)
        .map(|y| {
            let row: String = (card.left() + 1..card.right() - 1)
                .map(|x| symbol_at(app, x, y))
                .collect();
            row.trim().to_owned()
        })
        .collect()
}

/// One blank row, whether the text ends above it or runs on below.
#[test]
fn a_blank_row_keeps_the_text_off_the_bottom_border() {
    assert_eq!(text_rows(&mut long_entry_app("短")), ["1. short", ""]);

    let rows = text_rows(&mut long_entry_app("長"));
    assert_eq!(rows.last().map(String::as_str), Some(""), "{rows:?}");
    assert!(rows[..rows.len() - 1].iter().all(|row| !row.is_empty()));
}

/// Each page of a long entry opens on the last line of the one before, so
/// that none is passed over.
#[test]
fn paging_through_a_long_entry_shows_every_line_of_it() {
    let mut app = long_entry_app("長");
    let shown = |app: &mut App| -> Vec<String> {
        let mut rows = text_rows(app);
        rows.retain(|row| !row.is_empty());
        rows
    };
    let mut read = shown(&mut app);
    for _ in 0..2 {
        press_key(&mut app, Key::PageDown);
        settle(&mut app);
        let page = shown(&mut app);
        assert_eq!(page.first(), read.last(), "{page:?}");
        read.extend(page.into_iter().skip(1));
    }
    press_key(&mut app, Key::PageDown);
    settle(&mut app);
    read.extend(shown(&mut app));
    for sense in 1..=50 {
        let line = format!("{sense}. sense {sense}");
        assert!(read.contains(&line), "{line} was passed over: {read:?}");
    }
}

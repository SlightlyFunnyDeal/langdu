//! A word found under the pointer in either layout, the dictionary opened
//! and closed by it, and the wheel turning pages.

use bevy_app::App;
use bevy_input::keyboard::Key;

use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::layout::Slot;
use crate::ui::reading::saved::Saved;
use crate::ui::test_harness::{
    answer_speech, click_at, double_click_at, drawn_cell, focused, headless_app, holder,
    page_index, placed_at, popup, read_text, settle, target_of, voiced, wheel_at,
};
use crate::ui::voice::transport::Transport;
use plurimus::testing::{character, press_key};

fn reading_app(text: &str) -> App {
    let mut app = headless_app();
    read_text(&mut app, text);
    settle(&mut app);
    app
}

/// The second cell of a wide glyph is the glyph too, so a click anywhere
/// on a word focuses it, punctuation bound to it included.
#[test]
fn a_click_on_a_word_focuses_it() {
    let mut app = reading_app("今天天氣很好。");
    let (x, y) = drawn_cell(&app, "氣");

    click_at(&mut app, x + 1, y);
    assert_eq!(focused(&app), Some("天氣"));
    settle(&mut app);
    assert!(popup(&mut app).is_none(), "one click opened the dictionary");

    let (x, y) = drawn_cell(&app, "。");
    click_at(&mut app, x, y);
    assert_eq!(focused(&app), Some("好"));
}

/// A click on the page while the contents hold the keyboard hands it to
/// the reader with the word clicked focused, the list left open.
#[test]
fn a_click_on_the_page_gives_the_reader_the_keyboard() {
    let mut app = reading_app("今天天氣很好。");
    press_key(&mut app, character('t'));
    settle(&mut app);
    assert_eq!(holder(&mut app), Holder::Contents);

    let (x, y) = drawn_cell(&app, "很");
    click_at(&mut app, x, y);

    assert_eq!(holder(&mut app), Holder::Reader);
    assert_eq!(focused(&app), Some("很"));
}

/// In columns the glyph is found down its column, not along a line.
#[test]
fn a_click_on_a_word_set_in_columns_focuses_it() {
    let mut app = reading_app("今天天氣很好。");
    press_key(&mut app, character('v'));
    settle(&mut app);
    let (x, y) = drawn_cell(&app, "很");

    click_at(&mut app, x + 1, y);

    assert_eq!(focused(&app), Some("很"));
}

/// A double click focuses the word and opens the dictionary on it.
#[test]
fn a_double_click_on_a_word_opens_the_dictionary() {
    let mut app = reading_app("今天天氣很好。");
    let (x, y) = drawn_cell(&app, "氣");

    double_click_at(&mut app, x, y);
    settle(&mut app);
    assert_eq!(focused(&app), Some("天氣"));
    assert!(popup(&mut app).is_some(), "the double click opened nothing");
}

/// A press inside the open dictionary leaves it open; one outside it
/// closes it.
#[test]
fn a_click_outside_the_dictionary_closes_it_and_one_inside_does_not() {
    let mut app = reading_app(&"今天天氣很好。".repeat(30));
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    let area = popup(&mut app).expect("the dictionary opened");

    click_at(&mut app, area.x + area.width / 2, area.y + area.height / 2);
    settle(&mut app);
    assert!(popup(&mut app).is_some(), "a click inside closed it");

    let page = placed_at(&app, Slot::Page);
    click_at(&mut app, page.x, page.bottom() - 1);
    settle(&mut app);
    assert!(popup(&mut app).is_none(), "a click outside left it open");
}

/// A notch down over the page turns it on, and a notch up turns it back.
#[test]
fn the_wheel_over_the_page_turns_it() {
    let mut app = reading_app(&"今天天氣很好。".repeat(120));
    let page = placed_at(&app, Slot::Page);
    let (x, y) = (page.x + page.width / 2, page.y + page.height / 2);

    wheel_at(&mut app, x, y, true);
    assert_eq!(page_index(&app), 1);
    wheel_at(&mut app, x, y, false);
    assert_eq!(page_index(&app), 0);
}

fn touch_reading(text: &str) -> App {
    let mut app = reading_app(text);
    crate::ui::test_harness::touch_on(&mut app);
    app
}

/// Taps `glyph` where the page draws it, and lets the card settle.
fn tap(app: &mut App, glyph: &str) {
    let (x, y) = drawn_cell(app, glyph);
    click_at(app, x, y);
    settle(app);
    settle(app);
}

/// For a finger one tap looks a word up: it is focused and its card
/// opens, with no second tap timed against the first.
#[test]
fn for_a_finger_one_tap_opens_the_card_and_another_moves_it() {
    let mut app = touch_reading("今天天氣很好。");

    tap(&mut app, "氣");
    assert_eq!(focused(&app), Some("天氣"));
    assert!(popup(&mut app).is_some(), "one tap did not open the card");

    tap(&mut app, "今");
    assert_eq!(focused(&app), Some("今天"));
    assert!(popup(&mut app).is_some(), "the card closed on another word");
}

/// The card closes on a tap on blank page, and on its cross.
#[test]
fn for_a_finger_blank_page_and_the_cross_close_the_card() {
    let mut app = touch_reading("今天天氣很好。");
    let page = placed_at(&app, Slot::Page);
    tap(&mut app, "氣");
    click_at(&mut app, page.x + 1, page.bottom() - 1);
    settle(&mut app);
    assert!(popup(&mut app).is_none(), "blank page left it open");

    tap(&mut app, "氣");
    let card = popup(&mut app).expect("the card reopened");
    click_at(&mut app, card.right() - 3, card.y);
    settle(&mut app);
    assert!(popup(&mut app).is_none(), "the cross left it open");
}

/// The bar's save keeps the word with the card still open over it.
#[test]
fn for_a_finger_the_bars_save_keeps_the_card_open() {
    let mut app = touch_reading("今天天氣很好。");
    tap(&mut app, "氣");
    let save = target_of(&app, "word-save");

    click_at(&mut app, save.x + 1, save.y + 1);
    settle(&mut app);

    assert!(popup(&mut app).is_some(), "the save closed the card");
    assert!(app.world().resource::<Saved>().words().holds("天氣"));
}

/// A tap while the voice reads holds it and looks up the word tapped,
/// not the word it was saying.
#[test]
fn for_a_finger_a_tap_while_reading_shows_the_word_tapped() {
    let mut app = voiced(headless_app());
    read_text(&mut app, "今天天氣很好。我們去公園。");
    crate::ui::test_harness::touch_on(&mut app);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);
    assert!(app.world().resource::<Transport>().is_sounding());

    tap(&mut app, "氣");

    assert!(app.world().resource::<Transport>().is_paused());
    assert_eq!(
        focused(&app),
        Some("天氣"),
        "the card shows the word spoken"
    );
    assert!(popup(&mut app).is_some());
}

/// A press on the row along the bottom leaves the card standing, finger
/// or not: its keys act on the card.
#[test]
fn a_press_on_the_bottom_row_leaves_the_card_open() {
    let mut app = reading_app("今天天氣很好。");
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(popup(&mut app).is_some());
    let row = placed_at(&app, Slot::Hints);

    click_at(&mut app, row.right() - 2, row.y);
    settle(&mut app);

    assert!(
        popup(&mut app).is_some(),
        "a press on the row closed the card"
    );
}

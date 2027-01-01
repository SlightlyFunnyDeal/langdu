//! Stepping through a word's parts, and clicking one.

use bevy_app::App;
use bevy_input::keyboard::Key;

use crate::ui::reading::navigate::Focus;
use crate::ui::reading::state::Reading;
use crate::ui::test_harness::{
    double_click_at, drawn_cell, focused, headless_parts_app, read_text, run_command, settle,
};
use plurimus::input::KeyModifiers;
use plurimus::testing::{click, press_key, press_key_with};

/// A reader over a dictionary holding parts, reading `text` with the focus
/// on its first word.
fn reading_over(text: &str) -> App {
    let mut app = headless_parts_app();
    read_text(&mut app, text);
    settle(&mut app);
    app
}

fn onward(app: &mut App) {
    press_key_with(app, Key::ArrowRight, KeyModifiers::none().with_shift(true));
}

fn back(app: &mut App) {
    press_key_with(app, Key::ArrowLeft, KeyModifiers::none().with_shift(true));
}

/// Each arrow picks the part on its side: from the whole word the first or
/// the last, then the next that way, and off either end the whole word.
#[test]
fn shift_steps_to_the_part_on_its_side_and_back_to_the_whole_word() {
    let mut app = reading_over("很好天氣。");
    press_key(&mut app, Key::ArrowRight);
    assert_eq!(focused(&app), Some("天氣"), "not a word into the text");

    onward(&mut app);
    assert_eq!(focused(&app), Some("氣"));
    onward(&mut app);
    assert_eq!(focused(&app), Some("天氣"), "off the end is the whole word");

    back(&mut app);
    assert_eq!(focused(&app), Some("天"));
    onward(&mut app);
    assert_eq!(
        focused(&app),
        Some("氣"),
        "onward from a part is the next one"
    );
    back(&mut app);
    back(&mut app);
    assert_eq!(
        focused(&app),
        Some("天氣"),
        "off the start is the whole word"
    );
}

#[test]
fn a_word_of_one_character_has_no_parts_to_step_to() {
    let mut app = reading_over("天。");
    onward(&mut app);
    assert_eq!(focused(&app), Some("天"));
    assert!(app.world().resource::<Focus>().part().is_none());
}

/// A plain arrow leaves the part for the next whole word.
#[test]
fn an_arrow_from_a_part_moves_to_a_whole_word() {
    let mut app = reading_over("天氣很好。");
    onward(&mut app);
    press_key(&mut app, Key::ArrowRight);
    assert_eq!(focused(&app), Some("很好"));
    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(focused(&app), Some("天氣"), "the part outlived the move");
}

/// The card says what the part means, not the word.
#[test]
fn the_card_follows_the_part() {
    let mut app = reading_over("天氣很好。");
    onward(&mut app);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    let frame = plurimus::testing::composed_frame(&app);
    assert!(frame.contains("air"), "{frame}");
    assert!(!frame.contains("weather"), "{frame}");
}

/// In columns the word runs down, so ↓ picks its bottom part and ↑ its
/// top, and → crosses nothing.
#[test]
fn in_columns_shift_up_and_down_pick_the_top_and_bottom_parts() {
    let mut app = reading_over("天氣很好。");
    run_command(&mut app, "orientation-toggle");
    settle(&mut app);
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_shift(true),
    );
    assert_eq!(focused(&app), Some("天氣"));
    press_key_with(
        &mut app,
        Key::ArrowDown,
        KeyModifiers::none().with_shift(true),
    );
    assert_eq!(focused(&app), Some("氣"), "↓ is the bottom part");
    press_key_with(
        &mut app,
        Key::ArrowUp,
        KeyModifiers::none().with_shift(true),
    );
    press_key_with(
        &mut app,
        Key::ArrowUp,
        KeyModifiers::none().with_shift(true),
    );
    assert_eq!(focused(&app), Some("天氣"));
    press_key_with(
        &mut app,
        Key::ArrowUp,
        KeyModifiers::none().with_shift(true),
    );
    assert_eq!(focused(&app), Some("天"), "↑ is the top part");
}

/// A click on a character of the focused word picks the longest part
/// starting there, and on its first character the whole word.
#[test]
fn a_click_inside_the_focused_word_picks_the_part_there() {
    let mut app = reading_over("天氣很好。");
    let (x, y) = drawn_cell(&app, "氣");
    click(&mut app, x, y);
    assert_eq!(focused(&app), Some("氣"));

    let mut app = reading_over("天氣很好。");
    onward(&mut app);
    let (x, y) = drawn_cell(&app, "天");
    click(&mut app, x, y);
    assert_eq!(focused(&app), Some("天氣"));
}

/// A new text is read before the focus is reset, so a part of the old one
/// is never sliced out of the new, shorter or not, whole characters or not.
#[test]
fn a_part_does_not_outlive_its_text() {
    for next in ["天。", "a天氣很好。", "很好。"] {
        let mut app = reading_over("很好天氣。");
        press_key(&mut app, Key::ArrowRight);
        onward(&mut app);
        assert_eq!(focused(&app), Some("氣"));

        read_text(&mut app, next);
        settle(&mut app);
        let first = app.world().resource::<Reading>().focusable()[0].clone();
        let first = app.world().resource::<Reading>().word(&first).to_owned();
        assert_eq!(focused(&app), Some(first.as_str()), "after {next}");
    }
}

/// A double click on a character of the focused word opens the card on the
/// part its first click picked.
#[test]
fn a_double_click_inside_the_focused_word_opens_on_the_part() {
    let mut app = reading_over("天氣很好。");
    let (x, y) = drawn_cell(&app, "氣");
    double_click_at(&mut app, x, y);
    settle(&mut app);
    let frame = plurimus::testing::composed_frame(&app);
    assert!(frame.contains("air"), "{frame}");
}

/// For a finger a second tap on the focused word, however late, narrows it
/// while the card stands, the first tap having opened the card.
#[test]
fn for_a_finger_a_second_tap_narrows_the_word() {
    let mut app = reading_over("天氣很好。");
    crate::ui::test_harness::touch_on(&mut app);
    let (x, y) = drawn_cell(&app, "氣");
    click(&mut app, x, y);
    settle(&mut app);
    assert_eq!(focused(&app), Some("天氣"));
    assert!(crate::ui::test_harness::popup(&mut app).is_some());

    click(&mut app, x, y);
    settle(&mut app);

    assert_eq!(focused(&app), Some("氣"));
    assert!(crate::ui::test_harness::popup(&mut app).is_some());
}

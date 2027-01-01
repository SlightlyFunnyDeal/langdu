//! The paste box: what it takes, when the load chord reads it, and what
//! leaving it keeps.

use bevy_input::keyboard::Key;

use super::{OpenDraft, PasteOverlay};
use crate::ui::test_harness::{
    LAST_CELL, has_quit, headless_app, is_opening, marked, open_overlay, open_paste, reading,
    settle,
};
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, click, composed_frame, press_key, press_key_with, send_paste};

fn is_pasting(app: &mut bevy_app::App) -> bool {
    crate::ui::test_harness::is_open::<PasteOverlay>(app)
}

/// The load chord reads the paste box only while it stands: over the
/// files it reads nothing, and the picker stays.
#[test]
fn the_load_chord_reads_nothing_outside_the_paste_box() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "今天天氣很好。");
    press_key(&mut app, Key::Escape);
    open_overlay(&mut app);

    press_key_with(
        &mut app,
        character('s'),
        KeyModifiers::none().with_ctrl(true),
    );

    assert!(
        is_opening(&mut app),
        "the chord read the paste from the files"
    );
    assert_ne!(reading(&app).document().text(), "今天天氣很好。");
}

#[test]
fn the_paste_box_takes_a_paste() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "今天");
    settle(&mut app);

    assert!(composed_frame(&app).contains("今 天"));
}

#[test]
fn a_pasted_text_is_read_on_the_load_chord_and_the_box_closes() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "今天天氣很好。");
    press_key_with(
        &mut app,
        character('s'),
        KeyModifiers::none().with_ctrl(true),
    );

    assert_eq!(reading(&app).document().text(), "今天天氣很好。");
    assert!(!is_pasting(&mut app));
}

#[test]
fn escape_keeps_what_was_being_read() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "你好");
    press_key_with(
        &mut app,
        character('s'),
        KeyModifiers::none().with_ctrl(true),
    );

    open_paste(&mut app);
    send_paste(&mut app, "世界");
    press_key(&mut app, Key::Escape);

    assert!(!is_pasting(&mut app));
    assert_eq!(reading(&app).document().text(), "你好");
}

/// What was typed and not read survives the box closing, by Escape or by
/// a click outside, and is gone once it is read.
#[test]
fn the_draft_is_kept_until_it_is_read() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "今天");
    press_key(&mut app, Key::Escape);
    open_paste(&mut app);
    assert!(composed_frame(&app).contains("今 天"), "Escape lost it");

    click(&mut app, LAST_CELL.0, LAST_CELL.1);
    assert!(!is_pasting(&mut app), "the click outside left it");
    open_paste(&mut app);
    send_paste(&mut app, "天氣");
    press_key_with(
        &mut app,
        character('s'),
        KeyModifiers::none().with_ctrl(true),
    );
    assert_eq!(reading(&app).document().text(), "今天天氣");

    open_paste(&mut app);
    assert!(
        app.world().resource::<OpenDraft>().0.is_empty(),
        "it was kept"
    );
}

#[test]
fn q_types_into_the_paste_box_rather_than_quitting() {
    let mut app = headless_app();
    open_paste(&mut app);
    press_key(&mut app, character('q'));

    assert!(!has_quit(&app));
}

/// `Ctrl+Enter` is an escape sequence a terminal may spell in a way
/// crossterm cannot read, so it is the alias rather than the binding;
/// this pins that it still works where it is understood.
#[test]
fn the_load_chord_on_enter_still_works() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "世界");
    press_key_with(&mut app, Key::Enter, KeyModifiers::none().with_ctrl(true));

    assert_eq!(reading(&app).document().text(), "世界");
}

/// A click inside the box on nothing to type into is nothing to the
/// keyboard: what is typed after one is still text rather than a reader
/// command. Its border, by the title and at the side, is nothing.
#[test]
fn a_click_inside_leaves_the_paste_box_holding_the_keyboard() {
    let mut app = headless_app();
    open_paste(&mut app);
    let inside = marked::<PasteOverlay>(&app);
    for (x, y) in [(inside.right() - 2, inside.y), (inside.x, inside.y + 1)] {
        click(&mut app, x, y);
    }
    press_key(&mut app, character('q'));
    press_key_with(
        &mut app,
        character('s'),
        KeyModifiers::none().with_ctrl(true),
    );

    assert!(!has_quit(&app), "the q quit");
    assert_eq!(reading(&app).document().text(), "q");
}

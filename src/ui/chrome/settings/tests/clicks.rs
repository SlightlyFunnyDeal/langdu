//! The form under the mouse.

use super::*;
use crate::ui::test_harness::has_quit;
use plurimus::testing::{press_at, release_at};

/// The cell `drawn` begins at in the frame, each of its cells a
/// character of the frame's lines.
fn cell_of(app: &App, drawn: &str) -> (u16, u16) {
    let frame = composed_frame(app);
    let (y, row) = frame
        .lines()
        .enumerate()
        .find(|(_, row)| row.contains(drawn))
        .unwrap_or_else(|| panic!("{drawn}: {frame}"));
    let x = row[..row.find(drawn).expect("it is on the row")]
        .chars()
        .count();
    (x as u16, y as u16)
}

/// A click on a box ticks it, and the keyboard stays the form's rather
/// than going to the box, so a key typed after it is the form's.
#[test]
fn a_click_on_a_box_ticks_it_and_the_form_keeps_the_keyboard() {
    let mut app = settings_app(None);
    let (x, y) = cell_of(&app, "[ ]");
    press_at(&mut app, x + 1, y);
    assert_eq!(holder(&mut app), Holder::Settings, "the press took it");
    release_at(&mut app, x + 1, y);
    settle(&mut app);

    assert!(settings(&app).tones, "the box was not ticked");
    assert_eq!(at(&app), Field::Tones);
    assert_eq!(holder(&mut app), Holder::Settings);
    press_key(&mut app, character('q'));
    assert!(!has_quit(&app), "the q quit");
}

/// A click on a choice takes it, as ←→ would on its row, and the form
/// holds the keyboard all the while the button is down.
#[test]
fn a_click_on_a_choice_takes_it() {
    let mut app = settings_app(None);
    let (x, y) = cell_of(&app, "淺 色");
    press_at(&mut app, x, y);
    assert_eq!(holder(&mut app), Holder::Settings, "the press took it");
    release_at(&mut app, x, y);
    settle(&mut app);

    assert_eq!(settings(&app).theme, ThemeName::Light);
    assert_eq!(at(&app), Field::Theme);
    assert_eq!(holder(&mut app), Holder::Settings);
}

/// A click on a typed row's field hands it the keyboard, and what is
/// typed then is kept as that row's.
#[test]
fn a_click_on_a_typed_field_takes_what_is_typed() {
    let mut app = settings_app(None);
    go_to(&mut app, Field::Dictionary);
    let world = app.world_mut();
    let mut fields = world.query_filtered::<(&Field, &ComputedWidgetArea), With<TextInput>>();
    let field = fields
        .iter(world)
        .find(|(field, _)| **field == Field::Translator)
        .map(|(_, area)| area.0)
        .expect("the translator's field");
    click(&mut app, field.x + 1, field.y);
    settle(&mut app);
    for key in [character('5'), Key::Enter] {
        press_key(&mut app, key);
    }
    settle(&mut app);

    assert_eq!(at(&app), Field::Translator);
    let kept = settings(&app).translator.display().to_string();
    assert!(kept.contains('5'), "{kept}");
}

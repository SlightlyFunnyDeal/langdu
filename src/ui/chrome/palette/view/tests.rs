//! What the palette draws: each row's key, and a pick kept in view.

use bevy_app::App;
use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::layout::Rect;
use plurimus::widget::UiArea;

use super::{PaletteRows, spans};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::overlay::Pick;
use crate::ui::chrome::palette::Palette;
use crate::ui::chrome::palette::suggest::Suggestions;
use crate::ui::chrome::settings::SettingsRoot;
use crate::ui::chrome::theme::Theme;
use crate::ui::test_harness::{
    click_at, double_click_at, has_quit, headless_app, is_open, said, settle, wheel_at,
};
use crate::ui::text::ELLIPSIS;
use plurimus::testing::{character, composed_frame, press_key};

fn opened() -> App {
    let mut app = headless_app();
    press_key(&mut app, character('/'));
    settle(&mut app);
    app
}

fn picked(app: &mut App) -> String {
    let at = picked_at(app);
    let offered = app.world().resource::<Suggestions>();
    offered.rows()[at].label.clone()
}

/// The list is longer than the box, so a pick moved past its foot
/// scrolls the rows rather than leaving the pick drawn nowhere.
#[test]
fn the_pick_stays_in_view_past_the_foot() {
    let mut app = opened();
    let rows = app.world().resource::<Suggestions>().rows().len();

    for _ in 0..rows {
        press_key(&mut app, Key::ArrowDown);
    }
    settle(&mut app);

    let last = picked(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains(&last), "{last} is out of view: {frame}");
}

/// A doc with no room for all of it says it was cut.
#[test]
fn a_doc_cut_short_ends_in_an_ellipsis() {
    let app = opened();
    let suggestions = app.world().resource::<Suggestions>();
    let (label, badge) = suggestions.columns();
    let width = label + badge + 8;

    let drawn = spans(suggestions, 0, false, (width, &Theme::default()));

    let doc = &drawn.last().expect("the doc").content;
    assert!(doc.ends_with(ELLIPSIS), "{doc:?}");
}

/// Each row names the key that runs it, between what it is called and
/// what it does.
#[test]
fn a_row_shows_its_key_between_its_name_and_its_doc() {
    let mut app = opened();
    for letter in "contents-toggle".chars() {
        press_key(&mut app, character(letter));
    }
    settle(&mut app);

    let frame = composed_frame(&app);
    let row = frame
        .lines()
        .find(|row| row.contains("contents-toggle") && row.contains("顯 示"))
        .expect("the row is drawn");
    let name = row.find("contents-toggle").expect("its name");
    let key = row[name + "contents-toggle".len()..]
        .find(" t ")
        .expect("its key");
    let doc = row.find("顯 示").expect("its doc");
    assert!(name + key < doc, "{row}");
}

/// Where the rows are drawn.
fn rows_area(app: &mut App) -> Rect {
    let world = app.world_mut();
    let mut rows = world.query_filtered::<&UiArea, With<PaletteRows>>();
    fixed(*rows.single(world).expect("the rows"))
}

fn picked_at(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&Pick, With<PaletteRows>>();
    lists.single(world).expect("the list").at()
}

/// A click picks the row under it and leaves the line the keyboard.
#[test]
fn a_click_picks_the_row_under_it() {
    let mut app = opened();
    let rows = rows_area(&mut app);

    click_at(&mut app, rows.x + 1, rows.y + 2);
    assert_eq!(picked_at(&mut app), 2);

    press_key(&mut app, character('q'));
    assert!(!has_quit(&app), "the q quit");
}

/// What the row on line `y` of `frame` begins with, its border included.
fn command_on(frame: &str, y: u16) -> Option<String> {
    let line = frame.lines().nth(usize::from(y))?;
    line.split_whitespace().nth(1).map(str::to_owned)
}

/// Scrolled past its foot, the list stays where it is drawn as a row
/// above the pick is clicked, so a second click lands on the same row.
#[test]
fn a_click_on_a_scrolled_list_keeps_the_rows_where_they_were() {
    let mut app = opened();
    let rows = rows_area(&mut app);
    let presses = rows.height + 3;
    for _ in 0..presses {
        press_key(&mut app, Key::ArrowDown);
    }
    settle(&mut app);
    let before = command_on(&composed_frame(&app), rows.y);
    assert!(before.is_some(), "{}", composed_frame(&app));

    click_at(&mut app, rows.x + 1, rows.y);
    settle(&mut app);

    // The pick was on the last row drawn, a screen less one under the first.
    assert_eq!(picked_at(&mut app), usize::from(presses + 1 - rows.height));
    assert_eq!(command_on(&composed_frame(&app), rows.y), before);
}

/// A double click runs the row, as Enter does.
#[test]
fn a_double_click_runs_the_row() {
    let mut app = opened();
    for letter in "settings-open".chars() {
        press_key(&mut app, character(letter));
    }
    settle(&mut app);
    let rows = rows_area(&mut app);

    double_click_at(&mut app, rows.x + 1, rows.y);
    settle(&mut app);

    assert!(
        !app.world().resource::<Palette>().is_open(),
        "it did not run"
    );
    assert!(is_open::<SettingsRoot>(&mut app));
}

/// A notch of the wheel moves the pick a row.
#[test]
fn the_wheel_moves_the_pick() {
    let mut app = opened();
    let rows = rows_area(&mut app);

    wheel_at(&mut app, rows.x + 1, rows.y, true);
    wheel_at(&mut app, rows.x + 1, rows.y, true);
    assert_eq!(picked_at(&mut app), 2);
    wheel_at(&mut app, rows.x + 1, rows.y, false);
    assert_eq!(picked_at(&mut app), 1);
}

/// A double click below the last row offered runs nothing, the typed
/// line included.
#[test]
fn a_double_click_past_the_rows_runs_nothing() {
    let mut app = opened();
    for letter in "zzzz".chars() {
        press_key(&mut app, character(letter));
    }
    settle(&mut app);
    let rows = rows_area(&mut app);
    let before = said(&app).map(str::to_owned);

    double_click_at(&mut app, rows.x + 1, rows.y);
    settle(&mut app);

    assert_eq!(said(&app).map(str::to_owned), before);
    assert!(app.world().resource::<Palette>().is_open());
}

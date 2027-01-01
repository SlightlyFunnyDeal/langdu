//! The help: what it lists, in what order, and what typing does to it.

use crate::common::keys::{Holder, bindings};
use bevy_app::App;
use bevy_input::keyboard::Key;

use bevy_ecs::prelude::With;

use plurimus::widget::UiArea;

use super::{Help, HelpRoot, HelpRow, HelpRows, help_rows, line_for};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::overlay::Pick;
use crate::ui::chrome::theme::Theme;
use crate::ui::test_harness::{
    LAST_CELL, click_at, headless_app, hold_key, holder, read_text, settle, wheel_at,
};
use crate::ui::text::ELLIPSIS;
use plurimus::testing::{character, composed_frame, press_key};

fn keys_in(rows: &[HelpRow]) -> usize {
    rows.iter()
        .filter(|row| matches!(row, HelpRow::Key { .. }))
        .count()
}

fn opened() -> App {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    press_key(&mut app, character('?'));
    settle(&mut app);
    app
}

fn picked(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&Pick, With<HelpRows>>();
    lists.single(world).expect("the list").at()
}

/// Every binding is listed once, and those reaching the holder come first
/// under its own area's name.
#[test]
fn every_binding_is_listed_the_holders_first() {
    for over in Holder::ALL {
        let rows = help_rows(over, "", bindings());
        let reaching = bindings()
            .iter()
            .filter(|binding| binding.when.allows(over))
            .count();
        let first_area = rows
            .iter()
            .skip(1)
            .position(|row| matches!(row, HelpRow::Area(_)))
            .unwrap_or(rows.len() - 1);

        assert_eq!(keys_in(&rows), bindings().len(), "{over:?}");
        assert!(matches!(rows[0], HelpRow::Area(_)), "{over:?}");
        assert_eq!(first_area, reaching, "{over:?} listed others among its own");
    }
}

/// A doc with no room for all of it says it was cut.
#[test]
fn a_doc_cut_short_ends_in_an_ellipsis() {
    let row = HelpRow::Key {
        keys: "q".to_owned(),
        doc: "離開朗讀".repeat(10),
    };

    let line = line_for(&row, 40, &Theme::default());

    assert!(line.to_string().ends_with(ELLIPSIS), "{line}");
    assert!(line.width() <= 40, "{line}");
}

/// Typing narrows the list to the keys whose spelling, command or doc
/// holds what was typed, and keeps their areas over them.
#[test]
fn typing_narrows_what_is_listed() {
    let mut app = opened();
    assert_eq!(holder(&mut app), Holder::Help);

    for letter in "palette".chars() {
        press_key(&mut app, character(letter));
    }
    settle(&mut app);

    let rows = app.world().resource::<Help>().rows();
    let wanted = bindings()
        .iter()
        .filter(|binding| binding.line.contains("palette"))
        .count();
    assert_eq!(keys_in(rows), wanted, "{rows:?}");
    assert!(matches!(rows[0], HelpRow::Area(_)));
}

/// What nothing matches says so, rather than drawing an empty box.
#[test]
fn a_filter_matching_nothing_says_so() {
    let mut app = opened();
    for letter in "zzzz".chars() {
        press_key(&mut app, character(letter));
    }
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("沒 有 相 符 的 按 鍵"), "{frame}");
    let doc = app
        .world()
        .resource::<crate::ui::chrome::theme::Theme>()
        .doc;
    assert!(
        crate::ui::test_harness::is_drawn_in(&app, "符", doc),
        "drawn as the others are"
    );
}

/// The list is longer than the box, so moving past its foot scrolls the
/// pick into view rather than off the bottom. The last row is told by
/// the start of its doc, drawn a cell a glyph.
#[test]
fn the_pick_stays_in_view_past_the_foot() {
    let mut app = opened();
    let rows = app.world().resource::<Help>().rows().to_vec();
    let Some(HelpRow::Key { doc, .. }) = rows.last() else {
        panic!("the list ends on a key: {rows:?}");
    };
    let drawn: Vec<String> = doc.chars().take(4).map(String::from).collect();
    let last = drawn.join(" ");
    let first = composed_frame(&app);
    assert!(!first.contains(&last), "the whole list fits: {first}");

    for _ in 0..rows.len() {
        press_key(&mut app, Key::ArrowDown);
    }
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(
        frame.contains(&last),
        "the last row is out of view: {frame}"
    );
}

/// Held, an arrow carries the pick on a row for every repeat.
#[test]
fn a_held_arrow_moves_the_pick_for_every_repeat() {
    let mut app = opened();
    let first = picked(&mut app);

    hold_key(&mut app, Key::ArrowDown, 2);
    settle(&mut app);

    assert_eq!(picked(&mut app), first + 3);
}

fn is_open(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query_filtered::<(), With<HelpRoot>>()
        .iter(world)
        .next()
        .is_some()
}

/// Escape closes it and gives the keyboard back to what held it.
#[test]
fn escape_closes_it_and_the_reader_has_the_keyboard_again() {
    let mut app = opened();

    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Reader);
    assert!(!is_open(&mut app), "it is still open");
}

/// A click outside the box closes it as Escape does.
#[test]
fn a_click_outside_closes_it() {
    let mut app = opened();

    click_at(&mut app, LAST_CELL.0, LAST_CELL.1);
    settle(&mut app);

    assert!(!is_open(&mut app), "it is still open");
    assert_eq!(holder(&mut app), Holder::Reader);
}

/// A notch of the wheel outside the box is a reader scrolling, not
/// leaving: it stays, and a click there still closes it.
#[test]
fn a_wheel_outside_leaves_it_open() {
    let mut app = opened();

    wheel_at(&mut app, LAST_CELL.0, LAST_CELL.1, true);
    settle(&mut app);
    assert!(is_open(&mut app), "the wheel closed it");
    assert_eq!(holder(&mut app), Holder::Help);

    click_at(&mut app, LAST_CELL.0, LAST_CELL.1);
    settle(&mut app);
    assert!(!is_open(&mut app), "it is still open");
}

/// A click picks the row under it, a notch of the wheel the row after,
/// and the filter keeps the keyboard.
#[test]
fn a_click_and_the_wheel_pick_a_row() {
    let mut app = opened();
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&UiArea, With<HelpRows>>();
    let rows = fixed(*lists.single(world).expect("the list"));

    click_at(&mut app, rows.x + 1, rows.y + 3);
    assert_eq!(picked(&mut app), 3);
    wheel_at(&mut app, rows.x + 1, rows.y, true);
    assert_eq!(picked(&mut app), 4);
    assert_eq!(holder(&mut app), Holder::Help);
}

//! What a resize leaves of a scrolled list.

use bevy_app::App;
use bevy_ecs::prelude::With;
use plurimus::ratatui_core::layout::Rect;
use plurimus::terminal::TerminalSize;
use plurimus::ui::scroll::ScrollOffset;

use super::{chaptered, listed_at};
use crate::ui::reading::toc::ContentsList;
use crate::ui::test_harness::{headless_book_app, settle, wheel_at};
use plurimus::testing::{character, composed_frame, press_key};

/// A resize keeps a list where it was scrolled, rather than sending it
/// back to its top.
#[test]
fn a_resize_keeps_the_list_where_it_was_scrolled() {
    let (mut app, list, scrolled) = scrolled_by(5);
    assert!(scrolled > 0, "the wheel did not scroll the list");

    app.insert_resource(TerminalSize::new(100, 40));
    settle(&mut app);

    assert_ne!(
        listed_at(&mut app),
        list,
        "the resize did not move the list"
    );
    assert_eq!(offset(&mut app), scrolled, "{}", composed_frame(&app));
}

/// A list scrolled to its end that a resize makes taller is pulled back by
/// as many rows as it grew, so its last title stays at its foot rather than
/// above empty rows.
#[test]
fn a_resize_pulls_back_a_list_scrolled_to_its_end() {
    let (mut app, list, scrolled) = scrolled_by(TITLES);

    app.insert_resource(TerminalSize::new(100, 40));
    settle(&mut app);
    // The clamp sees the new area the frame after it is laid out.
    settle(&mut app);

    let grown = listed_at(&mut app).height - list.height;
    assert!(grown > 0, "the resize did not grow the list");
    let frame = composed_frame(&app);
    assert_eq!(offset(&mut app), scrolled - grown, "{frame}");
    assert!(frame.contains("篇 59"), "{frame}");
}

const TITLES: usize = 60;

/// A book of [`TITLES`] places with its list open and wheeled down
/// `notches` times: the app, where the list is, and how far it scrolled.
fn scrolled_by(notches: usize) -> (App, Rect, u16) {
    let titles: Vec<String> = (0..TITLES).map(|at| format!("篇{at:02}")).collect();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let mut app = headless_book_app(Some(chaptered(&titles, "今天天氣很好。")));
    press_key(&mut app, character('t'));
    settle(&mut app);
    let list = listed_at(&mut app);
    for _ in 0..notches {
        wheel_at(&mut app, list.x + 2, list.y + 1, true);
    }
    settle(&mut app);
    let scrolled = offset(&mut app);
    (app, list, scrolled)
}

/// How far the contents list is scrolled.
fn offset(app: &mut App) -> u16 {
    let world = app.world_mut();
    let mut offsets = world.query_filtered::<&ScrollOffset, With<ContentsList>>();
    offsets.single(world).expect("one list").0.y
}

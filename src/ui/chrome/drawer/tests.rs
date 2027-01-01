//! The drawer: what it holds, in what order, and what it says with
//! nothing to hold.

use bevy_app::App;
use bevy_input::keyboard::Key;
use jiff::ZonedDateTime;

use bevy_ecs::prelude::With;
use plurimus::widget::UiArea;

use super::{DrawerList, clock};
use crate::ui::chrome::help::HelpRows;
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::overlay::Pick;
use crate::ui::chrome::toast::Toasts;
use crate::ui::test_harness::{click_at, headless_app, holder, run_command, settle, wheel_at};
use plurimus::testing::{character, composed_frame, press_key};

fn picked(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&Pick, With<DrawerList>>();
    lists.single(world).expect("the list").at()
}

fn opened(app: &mut App) {
    press_key(app, character('m'));
    settle(app);
}

#[test]
fn with_nothing_said_it_says_so() {
    let mut app = headless_app();
    // The voice loading is said as every session starts.
    app.world_mut().insert_resource(Toasts::default());
    opened(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("訊 息"), "{frame}");
    assert!(frame.contains("還 沒 有 任 何 訊 息"), "{frame}");
    assert_eq!(holder(&mut app), Holder::Messages);
}

/// Every toast said this session is there, the newest first, long after
/// it left the screen, and a warning is marked.
#[test]
fn it_holds_every_toast_newest_first() {
    let mut app = headless_app();
    {
        let mut toasts = app.world_mut().resource_mut::<Toasts>();
        for at in 0..5 {
            toasts.say(format!("news{at}"));
        }
        toasts.warn("trouble");
        toasts.pretend_lapsed();
    }
    opened(&mut app);

    let frame = composed_frame(&app);
    let at = |said: &str| {
        frame
            .find(said)
            .unwrap_or_else(|| panic!("{said}: {frame}"))
    };
    assert!(at("trouble") < at("news4"), "newest is not first: {frame}");
    assert!(at("news4") < at("news0"), "{frame}");
    assert!(
        frame.contains("! trouble"),
        "the warning is not marked: {frame}"
    );
}

#[test]
fn escape_closes_it_and_gives_the_keyboard_back() {
    let mut app = headless_app();
    opened(&mut app);

    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Reader);
    assert!(!composed_frame(&app).contains("還 沒 有"));
}

/// A time is the reader's own clock's hours and minutes.
#[test]
fn a_time_is_written_as_hours_and_minutes() {
    let at: ZonedDateTime = "2026-11-23T12:04:59[UTC]".parse().expect("a time");

    assert_eq!(clock(&at), "12:04");
}

/// A click picks the row under it, a notch of the wheel the row after,
/// and the drawer keeps the keyboard.
#[test]
fn a_click_and_the_wheel_pick_a_row() {
    let mut app = headless_app();
    {
        let mut toasts = app.world_mut().resource_mut::<Toasts>();
        for at in 0..5 {
            toasts.say(format!("news{at}"));
        }
    }
    opened(&mut app);
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&UiArea, With<DrawerList>>();
    let rows = fixed(*lists.single(world).expect("the list"));

    click_at(&mut app, rows.x + 1, rows.y + 2);
    assert_eq!(picked(&mut app), 2);
    wheel_at(&mut app, rows.x + 1, rows.y, true);
    assert_eq!(picked(&mut app), 3);
    assert_eq!(holder(&mut app), Holder::Messages);
}

/// With the help standing over the drawer, a key moves the help's pick and
/// leaves the drawer's, which moves again once the help is closed.
#[test]
fn a_key_moves_only_the_topmost_lists_pick() {
    let mut app = headless_app();
    for at in 0..3 {
        (app.world_mut().resource_mut::<Toasts>()).say(format!("news{at}"));
    }
    opened(&mut app);
    run_command(&mut app, "help-open");
    settle(&mut app);
    assert_eq!(holder(&mut app), Holder::Help);

    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&Pick, With<HelpRows>>();
    assert_ne!(lists.single(world).expect("the help").at(), 0);
    assert_eq!(picked(&mut app), 0);

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    assert_eq!(picked(&mut app), 1);
}

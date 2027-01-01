use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;

use crate::ui::chrome::keys::{Holder, Keys};
use crate::ui::chrome::overlay::Pick;
use crate::ui::test_harness::{
    LAST_CELL, has_quit, headless_app, hold_key, holder, is_opening, marked, open_paste,
    press_burst, read_text, reading, run_command, said, settle, touch_on,
};
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, click, composed_frame, press_key, press_key_with, send_paste};

use crate::common::keymap::Keymap;

use crate::ui::chrome::palette::Palette;
use crate::ui::chrome::palette::suggest::Suggestions;
use crate::ui::chrome::palette::view::{PaletteInput, PaletteRoot, PaletteRows};

fn palette(app: &bevy_app::App) -> &Palette {
    app.world().resource::<Palette>()
}

#[test]
fn a_slash_or_a_colon_opens_the_palette_and_escape_closes_it() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");

    for opening in ['/', ':'] {
        press_key(&mut app, character(opening));
        settle(&mut app);
        assert!(palette(&app).is_open(), "{opening} did not open it");

        press_key(&mut app, Key::Escape);
        settle(&mut app);
        assert!(!palette(&app).is_open());
    }
}

/// A click inside the box is nothing to the keyboard: the line stays
/// open and what is typed after one is typed into it.
#[test]
fn a_click_inside_leaves_the_line_holding_the_keyboard() {
    let mut app = headless_app();
    press_key(&mut app, Key::F1);
    settle(&mut app);
    let (frame, line) = (marked::<PaletteRoot>(&app), marked::<PaletteInput>(&app));
    for (x, y) in [(frame.x, frame.y), (line.x, line.y)] {
        click(&mut app, x, y);
    }
    press_key(&mut app, character('q'));

    assert!(!has_quit(&app), "the q quit");
    assert!(palette(&app).is_open(), "the click closed it");
    assert_eq!(palette(&app).line(), "q");
}

/// Opened over the paste box, a click outside both closes the line
/// and the overlay under it, the reader taking the keyboard back and
/// the paste box keeping what was typed.
#[test]
fn a_click_outside_closes_the_line_and_the_overlay_under_it() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "你好");
    press_key(&mut app, Key::F1);
    click(&mut app, LAST_CELL.0, LAST_CELL.1);
    assert!(!palette(&app).is_open(), "the click left it open");
    assert!(!is_opening(&mut app), "the click left the overlay open");
    assert_eq!(holder(&mut app), Holder::Reader);

    open_paste(&mut app);
    press_key_with(
        &mut app,
        character('s'),
        KeyModifiers::none().with_ctrl(true),
    );
    assert_eq!(reading(&app).document().text(), "你好");
}

#[test]
fn a_key_pressed_before_it_opened_is_not_its_own() {
    let mut app = headless_app();
    press_key(&mut app, Key::Escape);
    press_key(&mut app, Key::F1);

    assert!(palette(&app).is_open(), "the earlier Escape closed it");
}

/// While it holds the keyboard the reader's own keys are its to type
/// with, or `q` would leave rather than spell.
#[test]
fn a_readers_key_types_rather_than_commands_while_it_is_open() {
    let mut app = headless_app();
    press_key(&mut app, character('/'));
    settle(&mut app);

    press_key(&mut app, character('q'));
    settle(&mut app);

    assert!(!has_quit(&app), "q left the reader");
    assert_eq!(palette(&app).line(), "q");
}

#[test]
fn what_is_typed_narrows_what_is_offered() {
    let mut app = headless_app();
    press_key(&mut app, character('/'));
    settle(&mut app);
    for letter in "quit".chars() {
        press_key(&mut app, character(letter));
    }
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("quit"), "{frame}");
    assert!(!frame.contains("respeak"), "{frame}");
}

#[test]
fn a_line_naming_nothing_is_refused_and_leaves_it_open() {
    let mut app = headless_app();
    press_key(&mut app, character('/'));
    settle(&mut app);
    for letter in "zzz".chars() {
        press_key(&mut app, character(letter));
    }

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert_eq!(said(&app), Some("無此指令：zzz"));
    assert!(palette(&app).is_open(), "it closed over a line to correct");
}

/// The whole point: a command run from the palette is the same command
/// a key runs, so it takes effect and the palette gets out of the way.
#[test]
fn running_the_picked_row_does_what_the_command_does() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");

    run_command(&mut app, "palette-open");
    settle(&mut app);
    for letter in "quit".chars() {
        press_key(&mut app, character(letter));
    }
    press_key(&mut app, Key::Enter);

    assert!(has_quit(&app));
}

/// A line and its Enter arriving between two ticks run the line, not the
/// row that was first before any of it was typed.
#[test]
fn a_line_sent_with_its_enter_runs_what_it_names() {
    let mut app = opened();

    press_burst(&mut app, "quit".chars().map(character).chain([Key::Enter]));

    assert!(has_quit(&app));
}

/// The same burst naming nothing is refused by what was typed.
#[test]
fn a_line_naming_nothing_sent_with_its_enter_is_refused() {
    let mut app = opened();

    press_burst(&mut app, "zzz".chars().map(character).chain([Key::Enter]));
    settle(&mut app);

    assert_eq!(said(&app), Some("無此指令：zzz"));
    assert!(palette(&app).is_open(), "it closed over a line to correct");
}

fn picked(app: &mut bevy_app::App) -> Option<String> {
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&Pick, With<PaletteRows>>();
    let at = lists.single(world).expect("the list").at();
    let offered = world.resource::<Suggestions>();
    offered.rows().get(at).map(|row| row.line.clone())
}

fn opened() -> bevy_app::App {
    let mut app = headless_app();
    press_key(&mut app, character('/'));
    settle(&mut app);
    app
}

fn type_line(app: &mut bevy_app::App, line: &str) {
    for letter in line.chars() {
        press_key(app, character(letter));
    }
    settle(app);
}

#[test]
fn tab_moves_the_pick_down_the_list_and_stops_at_the_top() {
    let mut app = opened();
    let first = picked(&mut app);

    press_key(&mut app, Key::Tab);
    settle(&mut app);
    assert_ne!(picked(&mut app), first);

    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, Key::ArrowUp);
    settle(&mut app);
    assert_eq!(picked(&mut app), first, "it moved past the first row");
}

/// Held, an arrow carries the pick on a row for every repeat.
#[test]
fn a_held_arrow_moves_the_pick_for_every_repeat() {
    let mut app = opened();
    let first = picked(&mut app);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    let third = picked(&mut app);
    assert_ne!(third, first, "the arrow did not move it");
    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, Key::ArrowUp);

    hold_key(&mut app, Key::ArrowDown, 1);
    settle(&mut app);

    assert_eq!(picked(&mut app), third);
}

/// The palette's keys are the binding table's, so a key a reader gives the
/// command moves its pick too, and the one it had does not.
#[test]
fn a_new_key_for_the_next_row_moves_the_pick() {
    let mut app = opened();
    let next = ("list-next".to_owned(), vec!["pgdn".to_owned()]);
    app.insert_resource(Keys(Keymap::with_overrides(&[next]).0));
    let first = picked(&mut app);

    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    assert_eq!(picked(&mut app), first, "its old key moved it");

    press_key(&mut app, Key::PageDown);
    settle(&mut app);
    assert_ne!(picked(&mut app), first, "its new key did not");
}

/// Closed and opened again between two ticks, the list is a new one over
/// the same empty line, and its pick is as good as the first one's.
#[test]
fn a_palette_opened_again_in_one_burst_has_a_pick() {
    let mut app = opened();
    let first = picked(&mut app);

    press_burst(&mut app, [Key::Escape, Key::F1]);
    settle(&mut app);
    assert!(palette(&app).is_open(), "it did not open again");
    assert_eq!(picked(&mut app), first);

    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    assert_ne!(picked(&mut app), first, "the pick is stuck");
}

/// A command is as reachable by its Chinese spelling as by its name,
/// which is what the aliases are for.
#[test]
fn a_command_is_run_by_its_chinese_spelling() {
    let mut app = opened();

    type_line(&mut app, "離開");
    press_key(&mut app, Key::Enter);

    assert!(has_quit(&app));
}

/// One key both completes and asks: a command still owing an argument
/// is written into the line rather than run, so the next thing typed
/// is the argument.
#[test]
fn a_row_still_owing_an_argument_is_filled_in_rather_than_run() {
    let mut app = opened();
    type_line(&mut app, "跳頁");

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(
        palette(&app).is_open(),
        "it ran a command short an argument"
    );
    assert_eq!(palette(&app).line(), "跳頁 ");
}

/// A finger's tap runs the row it lands on, whichever was in hand.
#[test]
fn a_tap_runs_the_row_it_lands_on() {
    let mut app = opened();
    touch_on(&mut app);
    type_line(&mut app, "open");
    settle(&mut app);
    let offered = app.world().resource::<Suggestions>().rows();
    let at = (offered.iter())
        .position(|row| row.line == "paste-open")
        .expect("it is offered");
    assert_ne!(at, 0, "the row in hand proves nothing");

    let rows = marked::<PaletteRows>(&app);
    let down = u16::try_from(at).expect("a row in view");
    click(&mut app, rows.x, rows.y + down);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Import, "the paste box's");
}

/// The row filled in brings its arguments up under the pointer, where one
/// click too many would run the first of them.
#[test]
fn a_click_too_many_does_not_run_the_argument_under_it() {
    for (is_touch, clicks) in [(true, 2), (false, 3)] {
        let mut app = opened();
        if is_touch {
            touch_on(&mut app);
        }
        type_line(&mut app, "cache-clear");
        settle(&mut app);
        let rows = marked::<PaletteRows>(&app);

        for _ in 0..clicks {
            click(&mut app, rows.x, rows.y);
            settle(&mut app);
        }

        assert!(palette(&app).is_open(), "touch {is_touch}: it ran");
        assert_eq!(palette(&app).line(), "cache-clear ");
        assert_ne!(app.world().resource::<Suggestions>().rows(), []);
    }
}

/// Opened over the paste box it must hand the box back, or a reader
/// who glanced at the commands would be left typing into nothing.
#[test]
fn closing_gives_the_keyboard_back_to_what_held_it() {
    let mut app = headless_app();
    open_paste(&mut app);
    settle(&mut app);

    press_key(&mut app, Key::F1);
    settle(&mut app);
    assert!(palette(&app).is_open());

    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!palette(&app).is_open());
    type_line(&mut app, "好");
    assert!(
        composed_frame(&app).contains("好"),
        "the paste box did not get the keyboard back: {}",
        composed_frame(&app)
    );
}

/// What cannot run is shown, and shown to be unrunnable, rather than
/// hidden: what it wants is something the reader can go and have.
#[test]
fn a_command_the_reader_cannot_run_is_marked_rather_than_hidden() {
    let mut app = opened();
    type_line(&mut app, "page-go");

    let offered = app.world().resource::<Suggestions>();
    assert_eq!(offered.rows().len(), 1);
    assert!(!offered.rows()[0].is_available, "no text has been read in");
}

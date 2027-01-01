//! What the window takes from the keyboard and leaves behind: keys spelled
//! as a terminal spells them, and overlays that leave nothing drawn.

use std::thread;

use bevy_ecs::prelude::With;
use bevy_input::keyboard::{Key, KeyCode};

use crate::client::settings::Zoom;
use bevy_camera::NormalizedRenderTarget;
use bevy_input::ButtonState;
use bevy_input::mouse::MouseScrollUnit;
use bevy_input::touch::TouchPhase;
use bevy_math::Vec2;
use bevy_window::{Window, WindowRef};
use plurimus::bevy_picking::pointer::{Location, PointerAction, PointerId, PointerInput};
use plurimus::testing::character;
use plurimus::text::TextEditor;

use super::{
    commit_in_window, key_in_window, primary_window, says, type_in_window, windowed,
    windowed_reading,
};
use crate::ui::chrome::layout::Slot;
use crate::ui::chrome::open::clipboard::{Clipboard, PATIENCE};
use crate::ui::chrome::open::{PageField, PasteEditor};
use crate::ui::chrome::palette::view::PaletteInput;
use crate::ui::desktop::cells::cell_of;
use crate::ui::desktop::say::SaidUnder;
use crate::ui::reading::popup::Popup;
use crate::ui::test_harness::{
    answer_speech, fixture_book, fixture_session, page_index, placed_at, popup, run_command,
    settle, typed, voiced,
};
use crate::ui::voice::transport::Transport;

/// Space reads aloud in the window, though winit names the key where a
/// terminal types it.
#[test]
fn space_reads_in_the_window() {
    let book = fixture_book(&["今天天氣很好。"]);
    let mut app = voiced(windowed_reading(Some(book), fixture_session(None)));
    settle(&mut app);

    type_in_window(&mut app, Key::Space, KeyCode::Space);
    answer_speech(&mut app);
    settle(&mut app);

    assert!(app.world().resource::<Transport>().is_sounding());
}

/// The card has no node of its own, so what it says sits at the window's
/// root; closing it takes that too, or the card stays drawn.
#[test]
fn a_closed_card_leaves_nothing_drawn() {
    let book = fixture_book(&["今天天氣很好。"]);
    let mut app = windowed_reading(Some(book), fixture_session(None));
    settle(&mut app);
    type_in_window(&mut app, Key::Enter, KeyCode::Enter);
    settle(&mut app);
    settle(&mut app);
    let world = app.world_mut();
    let said = (world.query_filtered::<&SaidUnder, With<Popup>>())
        .single(world)
        .expect("the card is said")
        .0;

    type_in_window(&mut app, Key::Enter, KeyCode::Enter);
    settle(&mut app);

    assert!(popup(&mut app).is_none(), "the card did not close");
    assert!(
        app.world().get_entity(said).is_err(),
        "the card stays drawn"
    );
}

/// Where the window asks the input method to show its candidates.
fn candidates_at(app: &mut bevy_app::App) -> Vec2 {
    let window = primary_window(app);
    app.world()
        .get::<Window>(window)
        .expect("a window")
        .ime_position
}

/// The candidates follow the caret: along the address as it is typed,
/// and down the paste box a line at a time.
#[test]
fn the_candidates_sit_under_the_caret() {
    let cell = cell_of(Zoom::default(), 1.0);
    let mut app = windowed(fixture_session(None));
    run_command(&mut app, "page-open");
    settle(&mut app);
    let empty = candidates_at(&mut app);
    commit_in_window(&mut app, "news");
    settle(&mut app);
    assert_eq!(
        candidates_at(&mut app) - empty,
        Vec2::new(4.0 * cell.x, 0.0)
    );

    let mut app = windowed(fixture_session(None));
    run_command(&mut app, "paste-open");
    settle(&mut app);
    let empty = candidates_at(&mut app);
    commit_in_window(&mut app, "颱風\n來襲");
    settle(&mut app);
    assert_eq!(
        candidates_at(&mut app) - empty,
        Vec2::new(4.0 * cell.x, cell.y)
    );
}

/// A scroll of `y` in `unit` at `at`, logical pixels in the window, as
/// winit reports a touchpad's, and a tick.
fn scroll_window_at(app: &mut bevy_app::App, at: Vec2, unit: MouseScrollUnit, y: f32) {
    let window = primary_window(app);
    let target = NormalizedRenderTarget::Window(
        WindowRef::Primary
            .normalize(Some(window))
            .expect("the primary window"),
    );
    let action = PointerAction::Scroll {
        unit,
        x: 0.0,
        y,
        phase: TouchPhase::Moved,
    };
    let location = Location {
        target,
        position: at,
    };
    for action in [PointerAction::Move { delta: Vec2::ZERO }, action] {
        (app.world_mut()).write_message(PointerInput::new(
            PointerId::Mouse,
            location.clone(),
            action,
        ));
        app.update();
    }
}

/// Over the page, a touchpad's swipe turns it once for three rows of
/// pixels, not once for every movement it reports.
#[test]
fn a_swipe_over_the_page_turns_it_once_a_step() {
    let chapter = "今天天氣很好。".repeat(120);
    let mut app = windowed_reading(Some(fixture_book(&[&chapter])), fixture_session(None));
    settle(&mut app);
    let page = placed_at(&app, Slot::Page);
    let cell = cell_of(Zoom::default(), 1.0);
    let middle = Vec2::new(
        f32::from(page.x + page.width / 2) * cell.x,
        f32::from(page.y + page.height / 2) * cell.y,
    );
    let fifth = 3.0 * cell.y / 5.0;
    let first = page_index(&app);

    for _ in 0..4 {
        scroll_window_at(&mut app, middle, MouseScrollUnit::Pixel, -fifth);
    }
    settle(&mut app);
    assert_eq!(page_index(&app), first, "a part of a step turned the page");

    scroll_window_at(&mut app, middle, MouseScrollUnit::Pixel, -fifth);
    settle(&mut app);
    assert_eq!(page_index(&app), first + 1);
}

fn is_input_method_on(app: &mut bevy_app::App) -> bool {
    let window = primary_window(app);
    app.world()
        .get::<Window>(window)
        .expect("a window")
        .ime_enabled
}

/// The input method is on only over what is typed into, so the page's
/// letter keys stay the reader's, and what it commits lands in the box
/// that holds the keyboard.
#[test]
fn the_input_method_types_into_the_box_that_holds_the_keyboard() {
    let mut app = windowed(fixture_session(None));
    settle(&mut app);
    assert!(!is_input_method_on(&mut app), "on over the page");

    run_command(&mut app, "paste-open");
    settle(&mut app);
    assert!(is_input_method_on(&mut app), "off over the paste box");
    commit_in_window(&mut app, "今天天氣很好。");
    let world = app.world_mut();
    let mut editors = world.query_filtered::<&TextEditor, With<PasteEditor>>();
    let pasted = editors
        .single(world)
        .expect("the paste box")
        .lock()
        .lines()
        .join("\n");
    assert_eq!(pasted, "今天天氣很好。");

    let mut app = windowed(fixture_session(None));
    run_command(&mut app, "page-open");
    settle(&mut app);
    commit_in_window(&mut app, "https://news.example/颱風");
    assert_eq!(typed::<PageField>(&mut app), "https://news.example/颱風");

    type_in_window(&mut app, Key::Escape, KeyCode::Escape);
    settle(&mut app);
    assert!(!is_input_method_on(&mut app), "on after the box closed");

    run_command(&mut app, "book-open");
    settle(&mut app);
    assert!(is_input_method_on(&mut app), "off over the file picker");

    let mut app = windowed(fixture_session(None));
    run_command(&mut app, "palette-open");
    settle(&mut app);
    assert!(is_input_method_on(&mut app), "off over the palette");
    commit_in_window(&mut app, "鳳梨酥");
    assert!(says(&mut app, "鳳梨酥"), "the commit is not in the palette");
}

/// What is typed into the paste box shows as it is typed: the box keeps
/// its text behind a lock, which no change to its widget announces.
#[test]
fn what_is_typed_into_the_paste_box_is_shown() {
    let mut app = windowed(fixture_session(None));
    run_command(&mut app, "paste-open");
    settle(&mut app);

    commit_in_window(&mut app, "颱風來襲");

    assert!(says(&mut app, "颱風來襲"));
}

/// The palette open in a window whose clipboard gives `copied`, and
/// Ctrl+V pressed in it.
fn pasting_into_the_palette(copied: fn() -> Result<String, String>) -> bevy_app::App {
    let mut app = windowed(fixture_session(None));
    app.insert_resource(Clipboard(copied));
    run_command(&mut app, "palette-open");
    settle(&mut app);
    let (command, code) = if cfg!(target_os = "macos") {
        (Key::Super, KeyCode::SuperLeft)
    } else {
        (Key::Control, KeyCode::ControlLeft)
    };
    key_in_window(&mut app, command, code, ButtonState::Pressed);
    type_in_window(&mut app, character('v'), KeyCode::KeyV);
    app
}

/// Copied text whose owner takes longer to give it than a frame waits.
const SLOW_TO_GIVE: fn() -> Result<String, String> = || {
    thread::sleep(PATIENCE * 3);
    Ok("朗讀".to_owned())
};

/// What is slow to come is pasted once it does, the window drawing on
/// meanwhile.
#[test]
fn a_slow_clipboard_is_pasted_when_it_answers() {
    let mut app = pasting_into_the_palette(SLOW_TO_GIVE);
    assert_eq!(typed::<PaletteInput>(&mut app), "", "a frame waited for it");

    thread::sleep(PATIENCE * 5);
    settle(&mut app);

    assert_eq!(typed::<PaletteInput>(&mut app), "朗讀");
}

/// A paste asked for in a box since closed does not land in the next one.
#[test]
fn a_late_paste_stays_out_of_another_box() {
    let mut app = pasting_into_the_palette(SLOW_TO_GIVE);
    run_command(&mut app, "overlay-close");
    run_command(&mut app, "palette-open");
    settle(&mut app);

    thread::sleep(PATIENCE * 5);
    settle(&mut app);

    assert_eq!(typed::<PaletteInput>(&mut app), "");
}

//! Where in its sentence each way of reading begins.

use bevy_app::App;
use bevy_input::keyboard::Key;

use std::time::Duration;

use super::{TWO_SENTENCES, carried_on_from, listening, progress, transport};
use crate::ui::test_harness::{
    answer_speech, focused_span, headless_app, read_text, settle, voiced,
};
use crate::ui::voice::playback::{Player, Playing};
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, press_key, press_key_with};

/// `TWO_SENTENCES` read in, the focus `steps` words on, and nothing read.
fn focused_on(steps: usize) -> App {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    step(&mut app, steps);
    app
}

fn step(app: &mut App, steps: usize) {
    for _ in 0..steps {
        press_key(app, Key::ArrowRight);
    }
}

/// Where the word in focus is begun, which is past the sentence's start.
fn at_the_focus(app: &App) -> Duration {
    let word = focused_span(app).expect("a focus");
    let begun = carried_on_from(app, word.start);
    assert!(begun > Duration::ZERO, "the lead-in reaches back past zero");
    begun
}

#[test]
fn reading_starts_at_the_focused_word() {
    let mut app = focused_on(2);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);

    assert_eq!(transport(&app).reading_from(), Some(0));
    assert!(
        progress(&app) > Duration::ZERO,
        "its first frame marks the sentence's first word"
    );
    settle(&mut app);
    assert_eq!(progress(&app), at_the_focus(&app));
}

/// The word pointed at is the one at the keystroke: looking on while the
/// clip is made does not move where it begins.
#[test]
fn a_focus_moved_while_the_clip_is_awaited_changes_nothing() {
    let mut app = focused_on(2);
    press_key(&mut app, character(' '));
    let pointed_at = focused_span(&app).expect("a focus");
    press_key(&mut app, Key::ArrowLeft);
    answer_speech(&mut app);
    settle(&mut app);

    assert_eq!(progress(&app), carried_on_from(&app, pointed_at.start));
}

#[test]
fn carrying_on_into_another_sentence_starts_at_its_focused_word() {
    let mut app = voiced(headless_app());
    listening(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    settle(&mut app);
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    press_key(&mut app, Key::ArrowRight);

    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);

    assert_eq!(transport(&app).reading_from(), Some(1));
    assert_eq!(progress(&app), at_the_focus(&app));
}

/// Only the reader's own word is begun at, and once: `a`, `R` and a loop
/// coming round read the sentence from its start.
#[test]
fn a_sentence_read_again_is_read_from_its_start() {
    let mut app = focused_on(2);
    press_key(&mut app, character('A'));
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    assert_eq!(transport(&app).reading_from(), Some(0));
    assert_eq!(progress(&app), Duration::ZERO, "the loop");

    let mut app = focused_on(2);
    press_key(&mut app, character('a'));
    answer_speech(&mut app);
    assert_eq!(progress(&app), Duration::ZERO, "a");

    let mut app = focused_on(2);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);
    assert!(progress(&app) > Duration::ZERO);
    press_key(&mut app, character('R'));
    settle(&mut app);
    answer_speech(&mut app);
    assert!(app.world().resource::<Playing>().span().is_some());
    assert_eq!(progress(&app), Duration::ZERO, "R");
}

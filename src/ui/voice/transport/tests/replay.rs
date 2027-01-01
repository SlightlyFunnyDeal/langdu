//! Hearing the sentence in hand again.

use bevy_input::keyboard::Key;

use super::{TWO_SENTENCES, transport};
use crate::ui::test_harness::{answer_speech, headless_app, press_alted, read_text, voiced};
use crate::ui::voice::playback::Player;
use plurimus::testing::{character, press_key};

/// With nothing playing, `a` reads the sentence in focus.
#[test]
fn a_reads_the_focused_sentence() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_alted(&mut app, Key::ArrowRight);

    press_key(&mut app, character('a'));

    assert_eq!(transport(&app).sentence, Some(1));
    assert!(!transport(&app).is_paused());
}

/// A reading held partway is read again from its sentence's start, which
/// space would carry on from where it stopped.
#[test]
fn a_reads_a_held_sentence_again() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    press_key(&mut app, character(' '));
    assert!(transport(&app).is_paused());
    let plays = app.world().resource::<Player>().plays();

    press_key(&mut app, character('a'));

    assert_eq!(transport(&app).sentence, Some(0));
    assert!(!transport(&app).is_paused(), "it did not read again");
    let played = app.world().resource::<Player>().plays();
    assert_eq!(played, plays + 1, "it carried on rather than starting over");
}

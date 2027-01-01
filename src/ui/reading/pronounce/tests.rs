//! Hearing the card's word: its recording played as a preview, nothing
//! asked of the voice, and a toast when there is nothing to play.

use std::path::PathBuf;
use std::time::Duration;

use bevy_app::App;
use bevy_input::keyboard::Key;
use rust_i18n::t;

use super::Pronouncing;
use crate::client::fetch::Fetchable;
use crate::client::fixtures::recordings_pack;
use crate::client::paths::{DEFAULT_RECORDINGS, in_data};
use crate::ui::test_harness::{
    answer_speech, arriving, click_at, drawn_cell, focused, headless_app, popup, read_text, said,
    settle, speech_double, target_of, touch_on, voiced,
};
use crate::ui::voice::playback::{Player, Playing, Progress};
use crate::ui::voice::transport::Transport;
use plurimus::testing::{character, press_key};

/// Its first word, 天氣, is in the fixture pack.
const TEXT: &str = "天氣很好。你好世界。";

/// An app reading `text`, the fixture pack where it looks, its card open
/// on the first word. Its voice is still loading, which a recording does
/// not wait on.
fn card_open_on(text: &str, pack: PathBuf) -> App {
    let mut app = headless_app();
    app.insert_resource(Pronouncing::at(pack));
    read_text(&mut app, text);
    open_card(&mut app);
    app
}

fn card_open(name: &str) -> App {
    card_open_on(TEXT, recordings_pack(name))
}

/// Opens the card on the focused word; it is placed on the tick after.
fn open_card(app: &mut App) {
    press_key(app, Key::Enter);
    settle(app);
}

fn speak(app: &mut App) {
    press_key(app, character('p'));
}

fn previews(app: &App) -> usize {
    app.world().resource::<Player>().previews()
}

#[test]
fn a_recorded_word_plays_with_nothing_asked_of_the_voice() {
    let mut app = card_open("recorded");
    assert_eq!(focused(&app), Some("天氣"));

    speak(&mut app);

    assert_eq!(previews(&app), 1, "the recording did not play");
    assert!(speech_double(&app).asked().is_none(), "the voice was asked");
    assert_eq!(said(&app), None);
}

#[test]
fn a_second_press_plays_it_again() {
    let mut app = card_open("again");

    speak(&mut app);
    speak(&mut app);

    assert_eq!(previews(&app), 2);
}

#[test]
fn a_word_with_no_recording_says_so() {
    let mut app = card_open_on("你好。", recordings_pack("unrecorded"));

    speak(&mut app);

    assert_eq!(previews(&app), 0);
    let unrecorded = t!("popup.unrecorded", word = "你好");
    assert_eq!(said(&app), Some(&*unrecorded));
}

#[test]
fn no_pack_says_what_to_fetch() {
    let mut app = card_open_on(TEXT, PathBuf::from("/nowhere/pack.zip"));

    speak(&mut app);

    assert_eq!(previews(&app), 0);
    let toast = said(&app).expect("the press went unanswered");
    assert!(toast.starts_with("/nowhere/pack.zip: "), "{toast}");
    assert!(toast.ends_with("langdu fetch recordings"), "{toast}");
}

/// Where the pack would be fetched to, the press offers it; nothing plays
/// until it is there.
#[test]
fn no_pack_where_a_fetch_would_leave_it_is_offered() {
    let mut app = card_open_on(TEXT, in_data(DEFAULT_RECORDINGS));

    speak(&mut app);

    let double = arriving(&mut app, 3);
    assert_eq!(double.what, Fetchable::Recordings);
    assert_eq!(previews(&app), 0);
}

/// The preview takes the sink, so carrying on feeds the sentence again
/// rather than resuming inside the word, from the word the card is on.
#[test]
fn carrying_on_after_a_word_reads_on_from_it() {
    let mut app = voiced(headless_app());
    app.insert_resource(Pronouncing::at(recordings_pack("carry-on")));
    read_text(&mut app, "今天天氣很好。");
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    open_card(&mut app);
    press_key(&mut app, Key::ArrowRight);

    assert_eq!(focused(&app), Some("天氣"));
    speak(&mut app);
    assert!(app.world().resource::<Transport>().is_paused());
    assert!(app.world().resource::<Playing>().span().is_none());

    press_key(&mut app, character(' '));
    assert!(!app.world().resource::<Transport>().is_paused());
    assert!(
        app.world().resource::<Playing>().span().is_some(),
        "the sentence was not fed again"
    );
    let begun = app.world().resource::<Progress>().reached();
    assert!(begun > Duration::ZERO, "it was read from its start");
}

/// The 🔊 ends the card's head, after the word.
#[test]
fn the_cards_head_ends_in_a_speaker() {
    let mut app = card_open("head");
    let card = popup(&mut app).expect("the card is open");

    let (x, y) = drawn_cell(&app, "🔊");

    assert_eq!(y, card.y + 1, "the 🔊 is not on the card's heading");
    assert_eq!(x + 2 + 2, card.right(), "the 🔊 does not end the heading");
}

/// The 🔊 is two cells, and a click on either plays the word; a click past
/// it plays nothing.
#[test]
fn a_click_on_the_speaker_plays_the_word() {
    let mut app = card_open("click");
    let (x, y) = drawn_cell(&app, "🔊");

    click_at(&mut app, x + 2, y);
    assert_eq!(previews(&app), 0, "a click past it played");

    click_at(&mut app, x + 1, y);
    assert_eq!(previews(&app), 1);
}

/// A finger finds it beside ☆ on the row along the bottom.
#[test]
fn the_card_offers_a_finger_its_speaker() {
    let mut app = voiced(headless_app());
    app.insert_resource(Pronouncing::at(recordings_pack("touch")));
    read_text(&mut app, TEXT);
    touch_on(&mut app);
    open_card(&mut app);
    settle(&mut app);

    let button = target_of(&app, "word-speak");
    click_at(&mut app, button.x + 1, button.y + 1);

    assert_eq!(previews(&app), 1);
}

/// A saved word's head opens with ★, which moves the 🔊 along with it.
#[test]
fn a_saved_words_speaker_is_found_past_its_star() {
    let mut app = card_open("saved");
    press_key(&mut app, character('s'));
    settle(&mut app);
    let (x, y) = drawn_cell(&app, "🔊");

    click_at(&mut app, x, y);

    assert_eq!(previews(&app), 1);
}

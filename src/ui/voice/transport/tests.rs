//! The keys a reading answers to, and the marks that follow the voice.

mod entry;
mod replay;

use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;

use crate::ui::reading::popup::Popup;
use crate::ui::test_harness::{
    answer_speech, focused_span, headless_app, headless_parts_app, page_index, popup, read_text,
    settle, speech_double, styled_page_rows, voiced,
};
use crate::ui::voice::playback::{Player, Playing, Progress};
use crate::ui::voice::transport::{LEAD_IN, Transport};
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, press_key, press_key_with};

use bevy_app::App;
use std::time::Duration;

use crate::ui::voice::timeline::Spoken;

const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";

/// Distinct sentences, long enough to paginate. Repeating one sentence
/// would make every one after the first a cache hit, which is right but
/// is not what a paging test is asking about.
fn many_sentences() -> String {
    ["今天天氣很好。", "你好世界。", "我們讀書。", "他說話。"]
        .iter()
        .cycle()
        .take(180)
        .copied()
        .collect()
}

fn transport(app: &App) -> &Transport {
    app.world().resource::<Transport>()
}

#[test]
fn space_reads_from_the_focused_sentence() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);

    press_key(&mut app, character(' '));

    assert_eq!(transport(&app).sentence, Some(0));
}

#[test]
fn space_again_holds_it_and_a_third_carries_on() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);

    press_key(&mut app, character(' '));
    assert!(transport(&app).is_paused(), "it did not hold");
    assert_eq!(transport(&app).sentence, Some(0));

    press_key(&mut app, character(' '));
    assert!(!transport(&app).is_paused(), "it did not carry on");
    assert_eq!(
        transport(&app).sentence,
        Some(0),
        "carrying on started somewhere else"
    );
}

/// The focus is how a reader says "from here" while the voice is held,
/// which is what spares the transport a second key.
#[test]
fn carrying_on_from_another_sentence_starts_there_instead() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    press_key(&mut app, character(' '));

    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    press_key(&mut app, character(' '));

    assert_eq!(transport(&app).sentence, Some(1));
    assert!(!transport(&app).is_paused());
}

/// Synthesis takes about as long as the speech it makes, so the next
/// sentence has to be in hand before this one ends. A batch is what
/// puts it there: the sentences are asked for together rather than one
/// after another, so the second is being spoken while the first is.
#[test]
fn the_next_sentence_is_asked_for_alongside_this_one() {
    let mut app = voiced(headless_app());

    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));

    let asked = speech_double(&app)
        .asked_for()
        .expect("a batch was asked for");
    assert!(
        asked.contains(&"你好世界。".to_owned()),
        "the next sentence was not asked for with this one: {asked:?}"
    );
}

#[test]
fn a_sentence_stride_moves_the_voice_while_it_is_reading() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);

    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );

    assert_eq!(transport(&app).sentence, Some(1));
}

/// The whole point of the estimate: the mark moves through the
/// sentence as the clip plays, rather than sitting on it.
#[test]
fn the_word_mark_moves_through_the_sentence_as_it_plays() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);
    let opening = app.world().resource::<Spoken>().word().cloned();

    app.world()
        .resource::<Player>()
        .pretend_position(Duration::from_millis(900));
    settle(&mut app);
    let later = app.world().resource::<Spoken>().word().cloned();

    assert!(opening.is_some(), "no word was marked at all");
    assert_ne!(opening, later, "the mark did not follow the voice");
}

/// The sentence being spoken is coloured and the word inside it is
/// picked out further, so a reader can see where the voice has reached
/// without the focus having moved.
#[test]
fn the_spoken_sentence_and_word_are_marked_apart_from_the_focus() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);

    let styled = styled_page_rows(&app);
    let first = styled.first().expect("a first row").to_owned();
    let marks: Vec<char> = first.chars().collect();

    // 今天 is where both the focus and the voice are, and 天氣 after it
    // is the same sentence but not the same word.
    assert_ne!(marks[0], '.', "the spoken word was not marked");
    assert_ne!(marks[4], '.', "the spoken sentence was not marked");
    assert_ne!(
        marks[0], marks[4],
        "the word being spoken reads the same as the rest of its sentence: {first}"
    );
}

/// A reader looking ahead has taken the page; a reading carrying on
/// underneath must not drag them back.
#[test]
fn turning_the_page_takes_it_from_the_voice_until_it_catches_up() {
    let mut app = voiced(headless_app());
    read_text(&mut app, &many_sentences());
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    assert_eq!(page_index(&app), 0);

    press_key(&mut app, Key::PageDown);
    settle(&mut app);
    assert_eq!(page_index(&app), 1, "the voice dragged the page back");

    press_key(&mut app, Key::PageUp);
    settle(&mut app);
    assert_eq!(page_index(&app), 0, "the page did not come back");
}

/// A reading carries on past a full stop, and the reader's page has to
/// carry on with it: giving the page back at every sentence boundary
/// would drag a reader who is looking ahead back once a second.
#[test]
fn carrying_on_to_the_next_sentence_leaves_the_reader_their_page() {
    let mut app = voiced(headless_app());
    read_text(&mut app, &many_sentences());
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    press_key(&mut app, Key::PageDown);
    settle(&mut app);
    assert_eq!(page_index(&app), 1);

    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    answer_speech(&mut app);
    settle(&mut app);

    assert_eq!(
        page_index(&app),
        1,
        "the next sentence took the page back from the reader"
    );
}

#[test]
fn a_new_text_stops_the_reading() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);

    read_text(&mut app, "另一段文字。");

    assert!(!transport(&app).is_reading(), "it read on into a new text");
}

/// Nothing is asked of a voice that has none, so a reader without the
/// checkpoints presses space to no effect rather than to a panic.
#[test]
fn space_does_nothing_while_the_voice_is_loading() {
    let mut app = headless_app();
    read_text(&mut app, TWO_SENTENCES);

    press_key(&mut app, character(' '));

    assert_eq!(transport(&app).sentence, Some(0));
    assert!(app.world().resource::<Playing>().span().is_none());
}

/// The voice 900 ms into the sentence it is reading; answers the word it
/// reached.
fn reaching_a_word(app: &mut App) -> std::ops::Range<usize> {
    app.world()
        .resource::<Player>()
        .pretend_position(Duration::from_millis(900));
    settle(app);
    let reached = app.world().resource::<Spoken>().word().cloned();
    reached.expect("the voice reached a word")
}

/// A reading of `text` under way, the voice 900 ms into its first
/// sentence, the focus left on the first word; answers the word it reached.
fn listening(app: &mut App, text: &str) -> std::ops::Range<usize> {
    read_text(app, text);
    press_key(app, character(' '));
    answer_speech(app);
    let reached = reaching_a_word(app);
    assert_ne!(
        focused_span(app),
        Some(reached.clone()),
        "the focus was there already"
    );
    reached
}

/// A reader pauses to look at what they just heard: the focus goes to the
/// word being spoken, and carrying on resumes the same sentence rather than
/// starting it over from the focus.
#[test]
fn a_pause_puts_the_focus_on_the_spoken_word() {
    let mut app = voiced(headless_app());
    let reached = listening(&mut app, TWO_SENTENCES);

    press_key(&mut app, character(' '));
    settle(&mut app);
    assert!(transport(&app).paused);
    assert_eq!(focused_span(&app), Some(reached));

    press_key(&mut app, character(' '));
    assert!(!transport(&app).paused);
    assert_eq!(transport(&app).sentence, Some(0));
    assert!(
        app.world().resource::<Playing>().span().is_some(),
        "it started over"
    );
}

/// With nothing yet sounding there is no word to go to, and the focus
/// stays where the reader left it.
#[test]
fn a_pause_before_anything_sounds_leaves_the_focus() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    let before = focused_span(&app);
    press_key(&mut app, character(' '));
    press_key(&mut app, character(' '));
    settle(&mut app);

    assert!(transport(&app).paused);
    assert_eq!(focused_span(&app), before);
}

/// A reader who paged ahead and then pauses, by Space or by Enter, is
/// brought back to the page the voice is on, since that is where the focus
/// now is.
#[test]
fn a_pause_brings_the_page_back_to_the_spoken_word() {
    for pausing in [character(' '), Key::Enter] {
        let mut app = voiced(headless_app());
        listening(&mut app, &many_sentences());
        press_key(&mut app, Key::PageDown);
        settle(&mut app);
        assert_eq!(page_index(&app), 1);

        press_key(&mut app, pausing.clone());
        settle(&mut app);

        assert_eq!(
            page_index(&app),
            0,
            "{pausing:?} left the page where it was"
        );
    }
}

/// Enter while the voice reads is a pause and a look-up of what was just
/// said; held, Enter is the card on the focus as it always was.
#[test]
fn enter_while_reading_pauses_and_looks_up_the_spoken_word() {
    let mut app = voiced(headless_app());
    let reached = listening(&mut app, TWO_SENTENCES);

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(transport(&app).paused);
    assert_eq!(focused_span(&app), Some(reached));
    assert!(popup(&mut app).is_some(), "no card opened");

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(popup(&mut app).is_none(), "the card did not close");
    assert!(transport(&app).paused, "closing the card carried on");
}

/// A card left open while listening follows the focus, so pausing shows
/// the spoken word in it rather than opening a second.
#[test]
fn an_open_card_shows_the_spoken_word_on_a_pause() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, Key::Enter);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    let reached = reaching_a_word(&mut app);

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(transport(&app).paused);
    assert_eq!(focused_span(&app), Some(reached));
    let world = app.world_mut();
    let cards = world
        .query_filtered::<(), With<Popup>>()
        .iter(world)
        .count();
    assert_eq!(cards, 1);
}

/// A reader listening to `text`, paused on the word the voice reached and
/// then `stepped` back that many words; answers the word the voice reached.
fn paused_and_stepped_back(app: &mut App, text: &str, stepped: usize) -> std::ops::Range<usize> {
    let reached = listening(app, text);
    press_key(app, character(' '));
    settle(app);
    for _ in 0..stepped {
        press_key(app, Key::ArrowLeft);
    }
    reached
}

fn progress(app: &App) -> Duration {
    app.world().resource::<Progress>().reached()
}

/// Where carrying on from the word starting at `byte` is to begin, as the
/// player publishes it: its reckoned start less the lead-in, to the
/// millisecond.
fn carried_on_from(app: &App, byte: usize) -> Duration {
    let spoken = app.world().resource::<Spoken>();
    let start = spoken.start_of(byte).expect("the word is placed");
    let begun = start.saturating_sub(LEAD_IN);
    Duration::from_millis(begun.as_millis() as u64)
}

/// A reader who pauses, steps back a word and carries on hears it from
/// that word, a little ahead of where it is reckoned to start.
#[test]
fn carrying_on_from_another_word_of_the_sentence_starts_there() {
    let mut app = voiced(headless_app());
    let reached = paused_and_stepped_back(&mut app, TWO_SENTENCES, 1);
    let chosen = focused_span(&app).expect("a focus");
    assert_ne!(chosen, reached, "the focus moved off the spoken word");
    let wanted = carried_on_from(&app, chosen.start);
    assert!(
        wanted > Duration::ZERO,
        "the lead-in reaches back past zero"
    );

    press_key(&mut app, character(' '));
    settle(&mut app);

    assert!(!transport(&app).paused);
    assert_eq!(progress(&app), wanted);
}

/// The lead-in reaches no further back than the clip's start.
#[test]
fn carrying_on_from_the_first_word_starts_the_clip_over() {
    let mut app = voiced(headless_app());
    paused_and_stepped_back(&mut app, TWO_SENTENCES, 3);
    assert_eq!(focused_span(&app).map(|word| word.start), Some(0));

    press_key(&mut app, character(' '));
    settle(&mut app);

    assert_eq!(progress(&app), Duration::ZERO);
}

/// A focus left where the pause put it is not a reader asking for
/// anything, so the voice carries on exactly where it stopped.
#[test]
fn carrying_on_from_the_spoken_word_does_not_move_the_voice() {
    let mut app = voiced(headless_app());
    paused_and_stepped_back(&mut app, TWO_SENTENCES, 0);
    let held = progress(&app);

    press_key(&mut app, character(' '));
    settle(&mut app);

    assert!(!transport(&app).paused);
    assert_eq!(progress(&app), held);
}

/// A part chosen inside a word is looked up on its own but heard as the
/// word it is part of, which is all the reckoning places.
#[test]
fn carrying_on_from_a_part_starts_at_its_word() {
    let mut app = voiced(headless_parts_app());
    paused_and_stepped_back(&mut app, "很好天氣很好。", 1);
    let word = focused_span(&app).expect("a focus");
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_shift(true),
    );
    let part = focused_span(&app).expect("a part");
    assert!(part.start > word.start, "a part past the word's start");
    let wanted = carried_on_from(&app, word.start);

    press_key(&mut app, character(' '));
    settle(&mut app);

    assert_eq!(progress(&app), wanted);
}

/// Held before its clip came there is nothing to place a word in yet, so
/// the word a focus was moved to is begun at once the clip is there.
#[test]
fn carrying_on_before_the_clip_came_starts_at_the_focus() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    press_key(&mut app, character(' '));
    press_key(&mut app, Key::ArrowRight);

    press_key(&mut app, character(' '));
    answer_speech(&mut app);

    assert!(!transport(&app).paused);
    assert_eq!(transport(&app).sentence, Some(0));
    settle(&mut app);
    let word = focused_span(&app).expect("a focus");
    assert!(word.start > 0, "the focus did not move");
    assert_eq!(progress(&app), carried_on_from(&app, word.start));
}

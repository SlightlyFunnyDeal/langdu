//! Saving the word in focus, and what the card and the file say of it.

use std::sync::Arc;

use crate::client::fixtures::temp_dir;
use crate::common::saved::Words;
use crate::reader::Reader;
use bevy_app::App;
use bevy_input::keyboard::Key;

use super::{SAVED_MARK, Saved};
use crate::ui::test_harness::{
    character, composed_frame, fixture_session, focused, headless_app, headless_app_over,
    headless_session_app, press_key, press_shifted, read_text, said, settle,
};

const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";

fn words(app: &App) -> &Words {
    app.world().resource::<Saved>().words()
}

#[test]
fn s_saves_the_word_in_focus_with_its_sentence() {
    let mut app = headless_app();
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, Key::ArrowRight);
    let word = focused(&app).expect("a word is in focus").to_owned();

    press_key(&mut app, character('s'));

    let saved = words(&app).saved();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].word, word);
    assert_eq!(saved[0].sentence, "今天天氣很好。");
    assert_eq!(saved[0].offset, "今天".len());
    assert!(said(&app).is_some_and(|said| said.contains(&word)));
}

#[test]
fn s_again_takes_the_word_off() {
    let mut app = headless_app();
    read_text(&mut app, TWO_SENTENCES);

    press_key(&mut app, character('s'));
    press_key(&mut app, character('s'));

    assert_eq!(words(&app).saved(), []);
}

/// A part in focus is the word a card shows, so it is the word saved.
#[test]
fn a_part_in_focus_is_what_is_saved() {
    let cedict = "天氣 天气 [tian1 qi4] /weather/\n天 天 [tian1] /sky/\n";
    let reader = Reader::load(cedict.as_bytes()).expect("the test dictionary");
    let mut app = headless_app_over(Arc::new(reader), None, fixture_session(None));
    read_text(&mut app, "天氣很好。");
    settle(&mut app);
    press_shifted(&mut app, Key::ArrowRight);
    assert_eq!(focused(&app), Some("天"), "the fixture's word has no part");

    press_key(&mut app, character('s'));

    assert_eq!(words(&app).saved()[0].word, "天");
    assert_eq!(words(&app).saved()[0].sentence, "天氣很好。");
}

#[test]
fn the_card_marks_a_saved_word_in_its_title() {
    let mut app = headless_app();
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    settle(&mut app);
    assert!(!composed_frame(&app).contains(SAVED_MARK));

    press_key(&mut app, character('s'));
    settle(&mut app);
    assert!(
        composed_frame(&app).contains(SAVED_MARK),
        "the card does not say"
    );

    press_key(&mut app, character('s'));
    settle(&mut app);
    assert!(
        !composed_frame(&app).contains(SAVED_MARK),
        "the mark stayed"
    );
}

#[test]
fn a_saved_word_is_in_the_file_a_later_session_reads() {
    let dir = temp_dir("saved-words-kept");
    let file = dir.join("words.tsv");
    let mut session = fixture_session(None);
    session.saved = Saved::kept_in(Words::default(), Some(file.clone()));
    let mut app = headless_session_app(None, session);
    read_text(&mut app, TWO_SENTENCES);

    press_key(&mut app, character('s'));

    let kept = crate::client::words::load(&file).expect("the file reads");
    assert_eq!(&kept, words(&app));
    assert!(kept.holds("今天"));
    let _ = std::fs::remove_dir_all(&dir);
}

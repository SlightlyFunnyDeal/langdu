//! `E`: the English of the sentence in hand, asked for again.

use bevy_app::App;

use super::{FIRST, TWO_SENTENCES, is_open, spaced, waiting};
use crate::common::batch::Batch;
use crate::ui::queue::jobs::{JobKind, Jobs};
use crate::ui::test_harness::{
    answer_speech, fixture_english, fixture_english_again, headless_app, read_text, run_command,
    said, settle, speech_double, voiced, without_translator,
};
use crate::ui::voice::cache::TranslationCache;
use plurimus::testing::{character, composed_frame, press_key};

/// A text whose first sentence alone has English, as a book that carries
/// some of its own.
fn half_translated() -> App {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    (app.world_mut().resource_mut::<TranslationCache>())
        .insert(FIRST.to_owned(), fixture_english(FIRST));
    settle(&mut app);
    app
}

fn english(app: &App) -> Option<&str> {
    app.world().resource::<TranslationCache>().english(FIRST)
}

/// The pane opens and says it is waiting, then shows the new English; the
/// rest of the chapter is not asked for with it.
#[test]
fn the_sentence_in_hand_is_translated_anew() {
    let mut app = half_translated();

    press_key(&mut app, character('E'));
    settle(&mut app);
    assert!(is_open(&app));
    let frame = composed_frame(&app);
    assert!(frame.contains(&spaced(&waiting())), "{frame}");

    answer_speech(&mut app);
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains(&fixture_english_again(FIRST)), "{frame}");
    assert!(app.world().resource::<Jobs>().rows().is_empty());
}

/// Where nothing comes back, the English there was is shown again.
#[test]
fn an_answer_that_fails_leaves_the_english_there_was() {
    let mut app = half_translated();
    press_key(&mut app, character('E'));
    let asked = speech_double(&app).asked();
    assert_eq!(asked, Some(Batch::Retranslate(vec![FIRST.to_owned()])));

    speech_double(&app).abandoned("the device failed");
    settle(&mut app);
    settle(&mut app);

    assert_eq!(english(&app), Some(fixture_english(FIRST).as_str()));
    let frame = composed_frame(&app);
    assert!(frame.contains(&fixture_english(FIRST)), "{frame}");
}

/// Taken back from the jobs before it was answered, it costs nothing either.
#[test]
fn a_cancelled_one_leaves_the_english_there_was() {
    let mut app = half_translated();
    press_key(&mut app, character('E'));

    run_command(&mut app, "job-cancel");
    speech_double(&app).cancelled();
    settle(&mut app);

    assert!(app.world().resource::<Jobs>().rows().is_empty());
    assert_eq!(english(&app), Some(fixture_english(FIRST).as_str()));
}

/// A sentence with no English has none to replace, so its chapter is asked
/// for, as opening the pane asks.
#[test]
fn a_sentence_with_no_english_is_asked_for_as_the_pane_asks() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);

    press_key(&mut app, character('E'));
    settle(&mut app);

    assert!(is_open(&app));
    let jobs = app.world().resource::<Jobs>();
    assert!(jobs.for_chapter(0, JobKind::Translate).is_some());
    assert!(matches!(
        speech_double(&app).asked(),
        Some(Batch::Translate(_))
    ));
}

/// With nothing to translate with it says so, and the pane stays shut.
#[test]
fn with_no_translator_it_is_refused() {
    let mut app = half_translated();
    without_translator(&mut app);
    settle(&mut app);

    press_key(&mut app, character('E'));

    assert_eq!(said(&app), Some("未載入翻譯模型"));
    assert!(!is_open(&app));
}

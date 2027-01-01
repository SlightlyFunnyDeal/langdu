//! What a reading has translated beside it, while `auto_translate` is on.

use bevy_app::App;
use bevy_ecs::system::RunSystemOnce;

use crate::client::settings::Setting;
use crate::ui::queue::jobs::{Job, JobId, JobKind, JobStatus, Jobs};
use crate::ui::test_harness::{
    answer_speech, change_setting, fixture_book, headless_book_app, run_command, said, settle,
    voiced, without_translator,
};
use crate::ui::voice::cache::TranslationCache;
use crate::ui::voice::transport::{Transport, Voice};
use plurimus::testing::{character, press_key};

use super::{FOUR_SENTENCES, TWO_SENTENCES};

/// A book of three chapters, with what is read aloud translated too.
fn translating_book() -> App {
    let book = fixture_book(&[TWO_SENTENCES, FOUR_SENTENCES, TWO_SENTENCES]);
    let mut app = voiced(headless_book_app(Some(book)));
    change_setting(&mut app, &Setting::AutoTranslate(true));
    app
}

fn read_aloud(app: &mut App) {
    press_key(app, character(' '));
    settle(app);
}

/// The queue, as the chapters it works and what it asks of each.
fn queued(app: &App) -> Vec<(Option<usize>, JobKind)> {
    let jobs = app.world().resource::<Jobs>().rows().iter();
    jobs.map(|job| (job.chapter(), job.kind())).collect()
}

fn translations(app: &App) -> Vec<JobId> {
    let jobs = app.world().resource::<Jobs>().rows().iter();
    jobs.filter(|job| job.kind() == JobKind::Translate)
        .map(Job::id)
        .collect()
}

/// The chapter read and the one after it are translated, behind both their
/// voices, so that no boundary waits on English.
#[test]
fn a_reading_has_its_chapters_translated_behind_their_voices() {
    let mut app = translating_book();
    assert_eq!(queued(&app), [], "something was asked for before a reading");

    read_aloud(&mut app);

    assert_eq!(
        queued(&app),
        [
            (Some(0), JobKind::Speak),
            (Some(1), JobKind::Speak),
            (Some(0), JobKind::Translate),
            (Some(1), JobKind::Translate),
        ]
    );
}

/// With the queue told not to follow, only the chapter being read is.
#[test]
fn a_queue_told_not_to_follow_translates_only_what_is_read() {
    let mut app = translating_book();
    run_command(&mut app, "auto-queue");

    read_aloud(&mut app);

    assert_eq!(
        queued(&app),
        [(Some(0), JobKind::Speak), (Some(0), JobKind::Translate)]
    );
}

/// A translation taken back stays taken back while the chapter is read, and
/// the chapter after is asked for as the reading comes to it.
#[test]
fn a_translation_taken_back_is_not_asked_for_again_until_the_next_chapter() {
    let mut app = translating_book();
    read_aloud(&mut app);

    for id in translations(&app) {
        app.world_mut().resource_mut::<Jobs>().cancel(id);
    }
    for _ in 0..3 {
        settle(&mut app);
    }
    assert_eq!(translations(&app), []);

    press_key(&mut app, character(']'));
    read_aloud(&mut app);

    let translated: Vec<_> = (queued(&app).into_iter())
        .filter(|(_, kind)| *kind == JobKind::Translate)
        .map(|(chapter, _)| chapter)
        .collect();
    assert_eq!(translated, [Some(1), Some(2)]);
}

/// With nothing to translate with, the reading is only spoken: a job queued
/// would fail at once, and say so in every chapter.
#[test]
fn with_no_translator_a_reading_is_only_spoken() {
    let mut app = translating_book();
    without_translator(&mut app);

    read_aloud(&mut app);

    assert_eq!(translations(&app), []);
}

/// Off, which is how it starts, nothing is translated that was not asked
/// for, and the command turns it on under a reading already under way.
#[test]
fn turned_on_under_a_reading_it_takes_that_reading_up() {
    let mut app = translating_book();
    run_command(&mut app, "auto-translate");
    assert_eq!(said(&app), Some("自動翻譯：關"));
    read_aloud(&mut app);
    assert_eq!(translations(&app), []);

    run_command(&mut app, "auto-translate");
    settle(&mut app);

    assert_eq!(said(&app), Some("自動翻譯：開"));
    assert_eq!(translations(&app).len(), 2);
}

/// At the next chapter too, the voice of the one after goes ahead of what
/// English is still to be made.
#[test]
fn every_voice_goes_ahead_of_the_english_still_to_be_made() {
    let mut app = translating_book();
    read_aloud(&mut app);

    press_key(&mut app, character(']'));
    read_aloud(&mut app);

    let kinds: Vec<_> = queued(&app).into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(
        kinds,
        [[JobKind::Speak; 3], [JobKind::Translate; 3]].concat()
    );
}

/// The queue told to follow in the middle of a chapter has the next one
/// translated at once, as it has it voiced.
#[test]
fn a_queue_told_to_follow_translates_the_next_chapter_at_once() {
    let mut app = translating_book();
    run_command(&mut app, "auto-queue");
    read_aloud(&mut app);
    assert_eq!(translations(&app).len(), 1);

    run_command(&mut app, "auto-queue");
    settle(&mut app);

    assert_eq!(translations(&app).len(), 2);
}

/// A translation taken back is asked for again by the next reading, though
/// it is of the same chapter.
#[test]
fn a_reading_started_again_asks_again() {
    let mut app = translating_book();
    read_aloud(&mut app);
    for id in translations(&app) {
        app.world_mut().resource_mut::<Jobs>().cancel(id);
    }

    let stop = |mut voice: Voice| voice.stop();
    app.world_mut().run_system_once(stop).expect("it runs");
    settle(&mut app);
    assert!(!app.world().resource::<Transport>().is_reading());
    assert_eq!(translations(&app), []);
    read_aloud(&mut app);

    assert_eq!(translations(&app).len(), 2);
}

/// A translation that was done and has lost its English since is made again
/// when its chapter is read.
#[test]
fn a_reading_has_english_that_went_made_again() {
    let mut app = translating_book();
    run_command(&mut app, "auto-queue");
    run_command(&mut app, "translate-chapter");
    for _ in 0..2 {
        answer_speech(&mut app);
        settle(&mut app);
    }
    let status = |app: &App| {
        let jobs = app.world().resource::<Jobs>();
        jobs.for_chapter(0, JobKind::Translate).map(Job::status)
    };
    assert_eq!(status(&app), Some(JobStatus::Done));
    app.insert_resource(TranslationCache::default());

    read_aloud(&mut app);

    assert_eq!(status(&app), Some(JobStatus::Waiting));
}

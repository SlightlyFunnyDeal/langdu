//! A chapter's job that was done, asked for again once the clips it finished
//! on are gone.

use bevy_app::App;

use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::{JobKind, JobStatus, Jobs};
use crate::ui::test_harness::{
    answer_speech, chapter, fixture_book, fixture_spoken, headless_book_app, run_command, settle,
    voiced,
};
use crate::ui::voice::cache::ClipCache;
use plurimus::testing::{character, press_key};

use super::TWO_SENTENCES;

/// The second chapter, which shares no sentence with the first.
const AFTER: &str = "我很好。他也好。";

/// A book of two chapters, both spoken whole, and then another voice picked.
fn revoiced_book() -> App {
    let book = fixture_book(&[TWO_SENTENCES, AFTER]);
    let mut app = voiced(headless_book_app(Some(book)));
    run_command(&mut app, "queue-book");
    for _ in 0..8 {
        answer_speech(&mut app);
    }
    assert_eq!(status(&app, 0), JobStatus::Done);
    assert_eq!(status(&app, 1), JobStatus::Done);
    (app.world_mut().resource_mut::<ClipCache>()).voice_as("another".to_owned());
    settle(&mut app);
    app
}

fn status(app: &App, chapter: usize) -> JobStatus {
    let jobs = app.world().resource::<Jobs>();
    let job = jobs.for_chapter(chapter, JobKind::Speak).expect("a job");
    job.status()
}

/// How many times the job called `title` has said it is done.
fn times_finished(app: &App, title: &str) -> usize {
    let journal = app.world().resource::<Toasts>().journal();
    (journal.iter())
        .filter(|said| said.text.contains(title))
        .count()
}

/// A reading asks again for the chapter it is in, and for the one after it,
/// so that it does not wait at the boundary on a clip nothing will make.
#[test]
fn a_reading_wakes_the_chapters_whose_clips_are_gone() {
    let mut app = revoiced_book();

    press_key(&mut app, character(' '));
    settle(&mut app);

    assert_ne!(status(&app, 0), JobStatus::Done);
    assert_ne!(status(&app, 1), JobStatus::Done);
}

/// With the queue told not to follow, the next chapter is left until it is
/// read itself, when play is not left waiting on it.
#[test]
fn play_in_a_lapsed_chapter_wakes_it() {
    let mut app = revoiced_book();
    run_command(&mut app, "auto-queue");
    press_key(&mut app, character(' '));
    settle(&mut app);
    assert_eq!(status(&app, 1), JobStatus::Done);

    press_key(&mut app, character(']'));
    press_key(&mut app, character(' '));
    settle(&mut app);

    assert_eq!(chapter(&app), 1);
    assert_ne!(status(&app, 1), JobStatus::Done);
}

/// Queueing the book by hand asks for what it no longer has, and nothing is
/// asked again of a chapter that has it all.
#[test]
fn queueing_the_book_again_wakes_only_what_is_short() {
    let mut app = revoiced_book();
    for sentence in ["今天天氣很好。", "你好世界。"] {
        (app.world_mut().resource_mut::<ClipCache>())
            .insert(sentence.to_owned(), fixture_spoken(&[0.25; 240]));
    }

    let finished = times_finished(&app, "第1章");

    run_command(&mut app, "queue-book");
    settle(&mut app);

    assert_eq!(times_finished(&app, "第1章"), finished, "it was woken");
    assert_ne!(status(&app, 1), JobStatus::Done);
}

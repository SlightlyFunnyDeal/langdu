//! A saved article's sentences and its job kept in step as its text, its job
//! or its clips go from under it.

use bevy_app::App;
use bevy_input::keyboard::Key;

use crate::client::fixtures::fixture_spoken;
use crate::client::kept::Kept;
use crate::client::queue::job::Job;
use crate::common::text::as_book;
use crate::ui::chrome::news::ReadLater;
use crate::ui::queue::jobs::{JobKind, JobStatus, Jobs};
use crate::ui::test_harness::{
    answer_speech, confirm, fetching, run_command, said, settle, temp_dir, voiced,
};
use crate::ui::voice::cache::ClipCache;
use plurimus::testing::{character, press_key};

use super::{PAGE, SENTENCES, TITLE, saved_news, saved_news_in};

/// What the page says once it has changed, its first sentence as it was.
const REWRITTEN: &str = "颱風今晚登陸。風雨漸強。民眾返家。";

/// The sentences of `PAGE` settled, of how many.
fn progress(app: &App) -> Option<(usize, usize)> {
    let world = app.world();
    let (clips, jobs) = (world.resource::<ClipCache>(), world.resource::<Jobs>());
    world.resource::<ReadLater>().progress(PAGE, clips, jobs)
}

/// The job voicing `PAGE`, if it has one.
fn job(app: &App) -> Option<&Job> {
    app.world().resource::<Jobs>().saved(PAGE, JobKind::Speak)
}

/// The news with `PAGE` kept and every sentence of it spoken before the
/// session, so that it has no job.
fn ready_news(name: &str) -> App {
    let dir = temp_dir(name);
    Kept::at(dir.join("articles")).keep_text(PAGE, TITLE, &SENTENCES.concat());
    saved_news_in(&dir, &SENTENCES)
}

fn cancel_job(app: &mut App) {
    app.world_mut().resource_mut::<Jobs>().cancel_saved(PAGE);
    settle(app);
}

/// Opens `PAGE` as a fetch that came to `text` would.
fn opened_fetched(app: &mut App, text: &str) {
    let says = fetching(app, PAGE);
    says.send(Ok(as_book(TITLE.to_owned(), text.to_owned())))
        .expect("listening");
    for _ in 0..2 {
        settle(app);
    }
}

/// A saved article that opens with another text is counted over it, and
/// voiced by a job for it rather than the one for the old text.
#[test]
fn a_saved_article_whose_text_changed_is_tracked_again() {
    let (mut app, _) = saved_news("in-step-changed");
    let old = job(&app).expect("a job").id();
    assert_eq!(progress(&app), Some((1, 2)));

    opened_fetched(&mut app, REWRITTEN);

    assert_eq!(progress(&app), Some((1, 3)));
    let new = job(&app).expect("a job").id();
    assert_ne!(new, old);
}

/// One opened as it was keeps what it had: the job the reader cancelled
/// stays cancelled.
#[test]
fn a_saved_article_opened_unchanged_stays_cancelled() {
    let (mut app, _) = saved_news("in-step-unchanged");
    cancel_job(&mut app);

    run_command(&mut app, &format!("url-open {PAGE}"));
    settle(&mut app);

    assert_eq!(app.world().resource::<ReadLater>().items().len(), 1);
    assert!(job(&app).is_none());
}

/// One whose copy is gone says nothing of its readiness until it is fetched
/// again, and from then on is counted and voiced.
#[test]
fn a_saved_article_whose_copy_went_is_tracked_once_fetched() {
    let mut app = saved_news_in(&temp_dir("in-step-unkept"), &[]);
    assert_eq!(progress(&app), None);

    opened_fetched(&mut app, &SENTENCES.concat());

    assert_eq!(progress(&app), Some((0, 2)));
    assert!(job(&app).is_some());
}

/// `l` on a saved article whose job was cancelled queues it again; pressed
/// once more, with the job there, it says the article is saved.
#[test]
fn l_on_a_cancelled_saved_article_queues_it_again() {
    let (mut app, _) = saved_news("in-step-again");
    cancel_job(&mut app);

    press_key(&mut app, character('l'));

    assert!(job(&app).is_some());
    assert_eq!(
        said(&app),
        Some(format!("已重新排入朗讀：{TITLE}").as_str())
    );
    press_key(&mut app, character('l'));
    assert_eq!(said(&app), Some("已經存在稍後讀"));
}

/// The same holds for `l` in the reader, over the saved article open there.
#[test]
fn l_in_the_reader_queues_a_cancelled_saved_article_again() {
    let (mut app, _) = saved_news("in-step-again-open");
    cancel_job(&mut app);
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    press_key(&mut app, character('l'));

    assert!(job(&app).is_some());
    assert_eq!(
        said(&app),
        Some(format!("已重新排入朗讀：{TITLE}").as_str())
    );
    press_key(&mut app, character('l'));
    assert_eq!(said(&app), Some("已經存在稍後讀"));
}

/// An article wholly spoken has no job and wants none.
#[test]
fn l_on_a_ready_saved_article_queues_nothing() {
    let mut app = ready_news("in-step-again-ready");

    press_key(&mut app, character('l'));

    assert!(job(&app).is_none());
    assert_eq!(said(&app), Some("已經存在稍後讀"));
}

/// Opens `PAGE` from its row and throws its first sentence's clip away.
fn respoken(app: &mut App) {
    press_key(app, Key::Enter);
    settle(app);
    press_key(app, character('R'));
    for _ in 0..2 {
        settle(app);
    }
    let clips = app.world().resource::<ClipCache>();
    assert!(!clips.holds(SENTENCES[0]), "nothing was thrown away");
}

/// A clip thrown away puts the saved article's job, done until then, back
/// to work, and not only the open chapter's.
#[test]
fn respeaking_wakes_the_saved_articles_finished_job() {
    let (app, _) = saved_news("in-step-respoken");
    let mut app = voiced(app);
    for _ in 0..2 {
        answer_speech(&mut app);
        settle(&mut app);
    }
    assert_eq!(job(&app).map(Job::status), Some(JobStatus::Done));

    respoken(&mut app);

    assert_ne!(job(&app).map(Job::status), Some(JobStatus::Done));
}

/// One spoken before the session has no job to wake, and is given one.
#[test]
fn respeaking_queues_a_ready_article_that_had_no_job() {
    let mut app = ready_news("in-step-respoken-ready");
    assert!(job(&app).is_none());

    respoken(&mut app);

    assert!(job(&app).is_some());
}

/// One whose job the reader cancelled before it was ready is left so.
#[test]
fn respeaking_leaves_a_cancelled_article_cancelled() {
    let (mut app, _) = saved_news("in-step-respoken-cancelled");
    cancel_job(&mut app);

    respoken(&mut app);

    assert!(job(&app).is_none());
}

/// Another voice has spoken none of it, so a ready article is queued in it.
#[test]
fn a_voice_switch_queues_a_ready_article() {
    let mut app = ready_news("in-step-switched");

    let mut clips = app.world_mut().resource_mut::<ClipCache>();
    clips.voice_as("another".to_owned());
    settle(&mut app);

    assert!(job(&app).is_some());
}

/// Clearing the whole cache takes a ready article's clips too, whichever
/// text is open.
#[test]
fn clearing_everything_queues_a_ready_article() {
    let mut app = ready_news("in-step-cleared");
    press_key(&mut app, Key::Escape);

    run_command(&mut app, "cache-clear all");
    confirm(&mut app);
    settle(&mut app);

    assert_eq!(progress(&app), Some((0, 2)));
    assert!(job(&app).is_some());
}

/// A text just replaced is not the one that was ready: its job, cancelled,
/// is not queued again by the next clip to land.
#[test]
fn a_replaced_text_is_not_remembered_as_ready() {
    let mut app = ready_news("in-step-replaced");
    opened_fetched(&mut app, REWRITTEN);
    cancel_job(&mut app);

    (app.world_mut().resource_mut::<ClipCache>())
        .insert("別的文章。".to_owned(), fixture_spoken(&[0.25; 240]));
    settle(&mut app);

    assert!(job(&app).is_none());
}

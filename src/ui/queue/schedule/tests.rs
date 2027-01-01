//! Working the queue against a voice that answers the way the thread does.

mod following;
mod lapsed;
mod shared;
mod translating;

use crate::client::queue::job::sentences_of;
use crate::ui::voice::cache::ClipCache;

use crate::ui::book::opened::Opened;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::{Job, JobKind, JobStatus, Jobs};
use crate::ui::test_harness::{
    answer_speech, fixture_book, fixture_spoken, headless_app, headless_book_app, queue_text,
    read_text, run_command, settle, speech_double, touched, voiced,
};
use crate::ui::voice::playback::Player;
use crate::ui::voice::speech::{Speech, SpeechDouble, VoiceState};
use bevy_app::App;
use bevy_input::keyboard::Key;
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, press_key, press_key_with};

const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";
const FIRST: &str = "今天天氣很好。";
const FOUR_SENTENCES: &str = "今天天氣很好。你好世界。我很好。他也好。";

/// A borrow is what marks a resource changed, and everything drawn
/// from one is rebuilt when it is - the jobs table row by row, the
/// hint row, the page. So a frame in which nothing happened has to
/// touch nothing, which is a discipline rather than an optimisation
/// and has been broken twice by systems that took what they only
/// wanted to read.
#[test]
fn a_frame_with_nothing_to_do_moves_nothing() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TWO_SENTENCES);
    answer_speech(&mut app);
    answer_speech(&mut app);
    settle(&mut app);

    let queue = touched::<Jobs>(&app);
    let voice = touched::<Speech>(&app);
    app.update();

    assert_eq!(
        touched::<Jobs>(&app),
        queue,
        "the queue was taken on a frame it had nothing to do"
    );
    assert_eq!(
        touched::<Speech>(&app),
        voice,
        "the voice was taken on a frame it had nothing to say"
    );
}

/// The removal of automatic synthesis: a chapter opened and looked at
/// is not a chapter the device has been told to spend an hour on.
#[test]
fn opening_a_text_queues_nothing() {
    let mut app = voiced(headless_app());

    read_text(&mut app, TWO_SENTENCES);

    assert!(
        app.world().resource::<Jobs>().rows().is_empty(),
        "a text was queued nobody asked for"
    );
    assert!(
        speech_double(&app).asked().is_none(),
        "the voice was asked for a text nobody asked to hear"
    );
}

/// Everything that synthesizes is a job, so the one path a reader
/// reaches by pressing play is the same path the queue runs.
#[test]
fn play_queues_the_open_chapter() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);

    press_key(&mut app, character(' '));

    let jobs = app.world().resource::<Jobs>();
    assert_eq!(jobs.rows().len(), 1, "play queued nothing");
    assert_eq!(jobs.rows()[0].chapter(), Some(0));
    assert!(
        speech_double(&app).asked().is_some(),
        "the job was queued and never worked"
    );
}

/// A reader who has jumped must not be queued behind a walk that
/// started at the top of the chapter.
#[test]
fn the_batch_leads_with_the_sentence_being_read() {
    let mut app = voiced(headless_app());
    read_text(&mut app, FOUR_SENTENCES);
    press_key(&mut app, character(' '));

    for _ in 0..3 {
        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
    }
    answer_speech(&mut app);

    let asked = speech_double(&app)
        .asked_for()
        .expect("a batch was asked for");
    assert_eq!(
        asked.first().map(String::as_str),
        Some("他也好。"),
        "{asked:?}"
    );
}

/// The cache is keyed by the words, so a text that says the same thing
/// twice would otherwise spend two rows of a batch on one answer.
#[test]
fn a_sentence_said_twice_is_asked_for_once() {
    let mut app = voiced(headless_app());
    read_text(&mut app, "你好。你好。");

    press_key(&mut app, character(' '));

    assert_eq!(
        speech_double(&app).asked_for(),
        Some(vec!["你好。".to_owned()]),
        "the same sentence was asked for twice"
    );
}

/// A job walks its whole chapter, not only what a reader listened to.
#[test]
fn a_job_runs_until_its_chapter_is_spoken_for() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));

    for _ in 0..4 {
        answer_speech(&mut app);
    }

    let cache = app.world().resource::<ClipCache>();
    assert!(cache.holds("今天天氣很好。"), "the first was left unsaid");
    assert!(cache.holds("你好世界。"), "the second was left unsaid");
    assert_eq!(
        app.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Done
    );
}

/// A checkpoint takes half a minute to load, so a reader may press play
/// long before the voice is ready. Nothing must be left believing the
/// job was already worked.
#[test]
fn a_chapter_wanted_before_the_voice_loaded_is_still_spoken() {
    let mut app = headless_app();
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));

    speech_double(&app).loaded(24_000);
    settle(&mut app);

    assert!(
        speech_double(&app).asked().is_some(),
        "the job was never worked, so nothing will ever be spoken"
    );
}

/// A voice that will never load must not leave the queue spinning.
#[test]
fn a_voice_that_failed_to_load_is_not_asked() {
    let mut app = headless_app();
    speech_double(&app).failed("no such directory");
    settle(&mut app);

    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));

    assert!(
        speech_double(&app).asked().is_none(),
        "a voice that cannot speak was asked to"
    );
}

/// A voice that cannot load fails every job waiting on it at once, and
/// says so once: the first job's title, and how many more.
#[test]
fn a_voice_that_failed_to_load_says_so_once_for_every_job() {
    let mut app = headless_app();
    {
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        for title in ["甲", "乙", "丙"] {
            let url = format!("https://a.example/{title}");
            jobs.queue_saved(&url, JobKind::Speak, title, sentences_of("世界。"));
        }
    }
    speech_double(&app).failed("no such directory");
    settle(&mut app);

    let journal = app.world().resource::<Toasts>().journal();
    let told: Vec<&str> = journal
        .iter()
        .map(|said| said.text.as_str())
        .filter(|text| ["甲", "乙", "丙"].iter().any(|title| text.contains(title)))
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("甲") && told[0].contains('2'), "{told:?}");
}

/// A chapter whose audio is all kept needs no voice, so it is done and not
/// failed where the voice's thread ends as it loads.
#[test]
fn a_chapter_that_is_kept_is_done_though_the_voice_is_gone() {
    let mut app = headless_app();
    let clip = fixture_spoken(&[0.25; 240]);
    (app.world_mut().resource_mut::<ClipCache>()).insert(FIRST.to_owned(), clip);
    read_text(&mut app, FIRST);
    press_key(&mut app, character(' '));
    app.world_mut().remove_resource::<SpeechDouble>();
    settle(&mut app);

    assert!(matches!(
        app.world().resource::<Speech>().state(),
        VoiceState::Failed(_)
    ));
    let jobs = app.world().resource::<Jobs>().rows();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].status(), JobStatus::Done);
}

/// The device fails a pass for reasons the next pass does not have, so
/// one failure is not proof of anything about the sentence.
#[test]
fn a_sentence_that_fails_once_is_asked_for_again() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TWO_SENTENCES);
    speech_double(&app).asked().expect("the first pass");

    speech_double(&app).spoke_badly("今天天氣很好。", "the device failed");
    speech_double(&app).spoke("你好世界。", 1.0);
    settle(&mut app);

    let asked = speech_double(&app)
        .asked_for()
        .expect("it was not asked again");
    assert_eq!(asked, ["今天天氣很好。".to_owned()], "{asked:?}");
}

/// A second failure gives up on it: one sentence must not pin its job,
/// and the queue behind it, for good.
#[test]
fn a_sentence_that_fails_twice_is_set_aside_and_counted() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TWO_SENTENCES);

    speech_double(&app).asked().expect("the first pass");
    for _ in 0..2 {
        speech_double(&app).spoke_badly("今天天氣很好。", "the device failed");
        speech_double(&app).spoke("你好世界。", 1.0);
        settle(&mut app);
        let _ = speech_double(&app).asked();
    }
    settle(&mut app);

    let jobs = app.world().resource::<Jobs>();
    assert_eq!(jobs.rows()[0].unmet(), 1, "the sentence still pins the job");
    assert_eq!(jobs.rows()[0].status(), JobStatus::Done);
}

/// A listener must not reach a wall at a chapter boundary, so the
/// chapter after the one being read is queued behind it.
#[test]
fn a_reading_queues_the_chapter_after_it() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        TWO_SENTENCES,
        FOUR_SENTENCES,
    ]))));
    press_key(&mut app, character(' '));
    settle(&mut app);

    let queued: Vec<usize> = app
        .world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .filter_map(Job::chapter)
        .collect();
    assert!(queued.contains(&0), "{queued:?}");
    assert!(queued.contains(&1), "the next chapter was not queued");
}

/// Following further than the next chapter would be queueing the book
/// without having been asked to.
#[test]
fn following_a_reading_stops_at_the_next_chapter() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        TWO_SENTENCES,
        FOUR_SENTENCES,
        TWO_SENTENCES,
    ]))));
    press_key(&mut app, character(' '));
    for _ in 0..4 {
        settle(&mut app);
    }

    let queued: Vec<usize> = app
        .world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .filter_map(Job::chapter)
        .collect();
    assert_eq!(queued, [0, 1]);
}

/// The next chapter's voice, taken back, stays so while this one is read,
/// and is asked for once the reading comes to it. The voice of the chapter
/// being read is always there, or the reading would wait on it for good.
#[test]
fn a_next_chapter_taken_back_is_asked_for_when_the_reading_reaches_it() {
    let book = fixture_book(&[TWO_SENTENCES, FOUR_SENTENCES, TWO_SENTENCES]);
    let mut app = voiced(headless_book_app(Some(book)));
    press_key(&mut app, character(' '));
    settle(&mut app);
    let queued = |app: &App| -> Vec<usize> {
        let jobs = app.world().resource::<Jobs>().rows().iter();
        jobs.filter_map(Job::chapter).collect()
    };
    let cancel = |app: &mut App, chapter: usize| {
        let mut jobs = app.world_mut().resource_mut::<Jobs>();
        let job = jobs.for_chapter(chapter, JobKind::Speak).map(Job::id);
        jobs.cancel(job.expect("a job"));
        for _ in 0..3 {
            settle(app);
        }
    };

    cancel(&mut app, 1);
    assert_eq!(queued(&app), [0], "it came back");
    cancel(&mut app, 0);
    assert_eq!(queued(&app), [0], "the reading was left with no voice");

    // The voice reads the chapter out and goes on into the next.
    for _ in 0..3 {
        answer_speech(&mut app);
        settle(&mut app);
        app.world().resource::<Player>().pretend_finished();
        settle(&mut app);
    }

    assert_eq!(app.world().resource::<Opened>().index(), 1);
    assert_eq!(queued(&app), [0, 1, 2]);
}

/// Off, only what a reader asks for is spoken - which is what a
/// machine that synthesizes slowly wants.
#[test]
fn a_queue_told_not_to_follow_queues_only_what_is_read() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        TWO_SENTENCES,
        FOUR_SENTENCES,
    ]))));

    run_command(&mut app, "auto-queue");
    press_key(&mut app, character(' '));
    settle(&mut app);

    assert_eq!(app.world().resource::<Jobs>().rows().len(), 1);
}

/// A job holds its chapter's sentences, and another book's chapters are
/// not the ones it holds.
#[test]
fn another_book_empties_the_queue() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    assert_eq!(app.world().resource::<Jobs>().rows().len(), 1);

    read_text(&mut app, "另一段文字。");
    settle(&mut app);

    assert!(
        app.world().resource::<Jobs>().rows().is_empty(),
        "the queue still holds the book before it"
    );
}

/// A chapter the cache already answers for in full is done the moment it
/// is queued, and says so once.
#[test]
fn a_chapter_already_spoken_for_is_done_without_a_pass() {
    let mut app = voiced(headless_app());
    for sentence in ["今天天氣很好。", "你好世界。"] {
        app.world_mut()
            .resource_mut::<ClipCache>()
            .insert(sentence.to_owned(), fixture_spoken(&[0.25; 240]));
    }

    queue_text(&mut app, TWO_SENTENCES);
    settle(&mut app);

    assert_eq!(
        app.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Done
    );
    assert!(speech_double(&app).asked().is_none(), "the voice was asked");
    let queue = touched::<Jobs>(&app);
    settle(&mut app);
    assert_eq!(touched::<Jobs>(&app), queue, "a done job was settled again");
}

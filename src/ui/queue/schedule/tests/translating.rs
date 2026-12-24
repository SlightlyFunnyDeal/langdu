//! A translation job worked beside the voice's, what it carries, and a
//! translator that will not read or is lost.

use super::*;
use crate::common::batch::Batch;
use crate::ui::queue::jobs::JobKind;
use crate::ui::test_harness::{fixture_english, said, translate_text};
use crate::ui::voice::cache::TranslationCache;
use crate::ui::voice::speech::SpeechDouble;

/// The translating half of what a job does, stated the way the
/// speaking half is: it walks its whole chapter and stops when there is
/// nothing left to answer for.
#[test]
fn a_translate_job_runs_until_its_chapter_is_translated() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);

    for _ in 0..4 {
        answer_speech(&mut app);
    }

    let held = app.world().resource::<TranslationCache>();
    assert_eq!(held.english(FIRST), Some(fixture_english(FIRST).as_str()));
    assert!(held.holds("你好世界。"), "the second was left untranslated");
    assert_eq!(
        app.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Done
    );
}

/// The two are separate work: a reader who wants a chapter read aloud
/// has not asked for its English, and either may be held alone.
#[test]
fn a_chapter_may_be_queued_for_both_kinds_at_once() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);

    run_command(&mut app, "queue-chapter");

    let kinds: Vec<JobKind> = app
        .world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .map(Job::kind)
        .collect();
    assert_eq!(kinds, [JobKind::Translate, JobKind::Speak], "{kinds:?}");
}

/// Order is the reader's, whichever kind a row is: a swap between the
/// models costs seconds, and grouping by kind would work the board out
/// of the order it is drawn in.
#[test]
fn the_queue_is_worked_in_its_own_order_whatever_the_kinds() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);
    run_command(&mut app, "queue-chapter");

    let asked = speech_double(&app).asked().expect("a batch was asked for");

    assert!(
        matches!(asked, Batch::Translate(_)),
        "the speaking job jumped the queue: {asked:?}"
    );
}

/// A checkpoint that will not read is the end of that kind of work
/// rather than of the session: the job says so, and the voice is
/// untouched.
#[test]
fn a_translator_that_would_not_read_fails_its_job_and_says_so() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);
    assert!(speech_double(&app).asked().is_some());

    speech_double(&app).translator_lost("no such directory");
    settle(&mut app);

    assert_eq!(
        app.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Failed
    );
    assert!(
        said(&app).is_some_and(|told| told.contains("中斷")),
        "{:?}",
        said(&app)
    );
    // What a command may do is settled a frame later, the snapshot it
    // is checked against being rebuilt before the replies are drained.
    settle(&mut app);
    run_command(&mut app, "translate-chapter");
    assert_eq!(said(&app), Some("未載入翻譯模型"));
}

/// A voice that failed to load leaves its thread serving, so the chapter
/// is still translated.
#[test]
fn a_voice_that_failed_to_load_leaves_the_translator_translating() {
    let mut app = headless_app();
    speech_double(&app).failed("no such directory");
    settle(&mut app);
    read_text(&mut app, TWO_SENTENCES);

    run_command(&mut app, "translate-chapter");
    settle(&mut app);

    assert!(
        matches!(speech_double(&app).asked(), Some(Batch::Translate(_))),
        "the chapter was not asked for"
    );
}

/// The translator is read on the thread the voice is read on, so a
/// thread that ended will never answer for one however good the
/// checkpoint is. Saying so is what stops a command being offered for
/// work nothing can do.
#[test]
fn a_thread_that_ended_leaves_nothing_to_translate_with() {
    let mut app = headless_app();
    speech_double(&app).failed("no such directory");
    app.world_mut().remove_resource::<SpeechDouble>();
    settle(&mut app);
    read_text(&mut app, TWO_SENTENCES);

    run_command(&mut app, "translate-chapter");

    assert_eq!(said(&app), Some("未載入翻譯模型"));
    assert!(
        app.world().resource::<Jobs>().rows().is_empty(),
        "a job was queued for a thread that is gone"
    );
}

/// Losing the translator is the end of translating and nothing else: a
/// chapter read aloud after it is a pass like any other.
#[test]
fn a_lost_translator_leaves_later_speaking_alone() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);
    assert!(speech_double(&app).asked().is_some());
    speech_double(&app).translator_lost("no such directory");
    settle(&mut app);

    run_command(&mut app, "queue-chapter");
    for _ in 0..4 {
        answer_speech(&mut app);
    }

    let statuses: Vec<(JobKind, JobStatus)> = app
        .world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .map(|job| (job.kind(), job.status()))
        .collect();
    assert_eq!(
        statuses,
        [
            (JobKind::Translate, JobStatus::Failed),
            (JobKind::Speak, JobStatus::Done)
        ]
    );
}

/// Every translation waiting when the translator goes is one it will never
/// answer, and the reading queued behind them must not wait on them.
#[test]
fn a_lost_translator_fails_every_translation_and_the_queue_moves_on() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        TWO_SENTENCES,
        FOUR_SENTENCES,
    ]))));
    run_command(&mut app, "translate-book");
    run_command(&mut app, "queue-chapter");
    assert!(matches!(
        speech_double(&app).asked(),
        Some(Batch::Translate(_))
    ));

    speech_double(&app).translator_lost("no such directory");
    settle(&mut app);
    settle(&mut app);

    let jobs = app.world().resource::<Jobs>();
    let translating: Vec<JobStatus> = jobs
        .rows()
        .iter()
        .filter(|job| job.kind() == JobKind::Translate)
        .map(Job::status)
        .collect();
    assert_eq!(translating, [JobStatus::Failed, JobStatus::Failed]);
    assert!(
        matches!(speech_double(&app).asked(), Some(Batch::Speak(_))),
        "the reading waited on translations nothing will answer"
    );
}

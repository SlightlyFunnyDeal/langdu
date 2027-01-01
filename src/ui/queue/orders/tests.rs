//! What the queue's commands do to the jobs chosen.

use bevy_app::App;
use bevy_input::keyboard::Key;

use crate::ui::queue::jobs::{JobKind, JobStatus, Jobs};
use crate::ui::test_harness::{
    answer_speech, fixture_book, headless_app, headless_book_app, jobs_screen, queue_text,
    read_text, run_command, said, settle, speech_double, voiced,
};
use crate::ui::voice::transport::Transport;
use plurimus::testing::{character, press_key};

const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";

/// More sentences than one pass carries under test, so a job that is
/// put back to work still has something to do.
const FOUR_SENTENCES: &str = "今天天氣很好。你好世界。我很好。他也好。";

fn queued(app: &mut App) -> &Jobs {
    app.world().resource::<Jobs>()
}

/// The whole book in one asking, which is what preparing a novel for
/// export or a journey means.
#[test]
fn a_book_queues_every_chapter() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        TWO_SENTENCES,
        "我很好。",
        "他也好。",
    ]))));

    run_command(&mut app, "queue-book");

    assert_eq!(queued(&mut app).rows().len(), 3);
}

/// A queue nobody chose from has nothing to act on, and saying so is
/// more use than a key that appears not to work.
#[test]
fn a_command_with_nothing_chosen_is_refused() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);

    run_command(&mut app, "job-pause");

    assert_eq!(said(&app), Some("沒有選取任務"));
}

/// Held, the queue passes over it: the device is the reader's to stop
/// spending.
#[test]
fn a_paused_job_is_not_worked() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, FOUR_SENTENCES);
    jobs_screen(&mut app);
    assert!(speech_double(&app).asked().is_some(), "nothing was asked");

    run_command(&mut app, "job-pause");
    answer_speech(&mut app);
    settle(&mut app);

    assert_eq!(queued(&mut app).rows()[0].status(), JobStatus::Paused);
    assert!(
        speech_double(&app).asked().is_none(),
        "a held job was worked anyway"
    );
}

/// `p` pauses the job under the cursor, and `h` does nothing.
#[test]
fn p_pauses_the_job_under_the_cursor() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, FOUR_SENTENCES);
    jobs_screen(&mut app);

    press_key(&mut app, character('h'));
    assert_ne!(queued(&mut app).rows()[0].status(), JobStatus::Paused);

    press_key(&mut app, character('p'));
    assert_eq!(queued(&mut app).rows()[0].status(), JobStatus::Paused);
}

/// And started again, it carries on from where the cache left it.
#[test]
fn a_started_job_is_worked_again() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, FOUR_SENTENCES);
    jobs_screen(&mut app);
    run_command(&mut app, "job-pause");
    answer_speech(&mut app);
    assert!(speech_double(&app).asked().is_none());

    run_command(&mut app, "job-start");
    settle(&mut app);

    assert!(
        speech_double(&app).asked().is_some(),
        "a job put back to work was not"
    );
}

#[test]
fn a_cancelled_job_leaves_the_queue() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TWO_SENTENCES);
    jobs_screen(&mut app);

    run_command(&mut app, "job-cancel");

    assert!(queued(&mut app).rows().is_empty());
}

/// Cancel means stop making and stop consuming: a reading left to
/// drain the cache would go quiet with no word about why. It is asked
/// about first, and this is the answer yes.
#[test]
fn cancelling_the_chapter_being_read_stops_the_reading() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    assert!(app.world().resource::<Transport>().is_reading());

    jobs_screen(&mut app);
    run_command(&mut app, "job-cancel");
    settle(&mut app);
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(
        !app.world().resource::<Transport>().is_reading(),
        "the reading was left to run out of clips"
    );
    assert_eq!(said(&app), Some("已取消，朗讀停止"));
}

/// Taking a chapter's English back leaves the voice with every clip it
/// had, so the reading carries on: only the job that feeds it stops it.
#[test]
fn cancelling_a_translation_leaves_the_reading_alone() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    run_command(&mut app, "translate-chapter");
    jobs_screen(&mut app);
    // The reading queued the speaking job first, so the translation is
    // the row below it.
    press_key(&mut app, Key::ArrowDown);
    assert_eq!(queued(&mut app).rows()[1].kind(), JobKind::Translate);
    assert!(app.world().resource::<Transport>().is_reading());

    run_command(&mut app, "job-cancel");
    settle(&mut app);

    assert!(
        app.world().resource::<Transport>().is_reading(),
        "cancelling a translation stopped the reading"
    );
}

/// Translating needs a text as much as a checkpoint, and the palette
/// says which is missing rather than refusing only once it is asked.
#[test]
fn translating_with_no_book_is_refused_for_the_book() {
    let mut app = voiced(headless_app());

    run_command(&mut app, "translate-chapter");

    assert_eq!(said(&app), Some("尚無文字"));
}

/// A pass the app gave up on is not one that failed: nothing is left
/// stranded, and the voice is not blamed for it.
#[test]
fn a_cancelled_pass_strands_no_sentence_and_reports_no_trouble() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, FOUR_SENTENCES);
    assert!(speech_double(&app).asked().is_some());

    speech_double(&app).cancelled();
    settle(&mut app);

    assert_eq!(
        said(&app),
        None,
        "the reader was told off for their own cancel"
    );
    assert!(
        speech_double(&app).asked().is_some(),
        "the queue was left waiting on a pass that will never answer"
    );
}

/// Order is what a reader arranges bulk work by, the reading having
/// its own way to the front.
#[test]
fn a_job_moves_through_the_queue() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        TWO_SENTENCES,
        "我很好。",
    ]))));
    run_command(&mut app, "queue-book");
    jobs_screen(&mut app);
    assert_eq!(queued(&mut app).rows()[0].chapter(), Some(0));

    press_key(&mut app, Key::ArrowDown);
    run_command(&mut app, "job-move up");

    assert_eq!(
        queued(&mut app).rows()[0].chapter(),
        Some(1),
        "the second job did not move up"
    );
}

#[test]
fn a_move_with_no_direction_is_refused_with_the_ones_there_are() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TWO_SENTENCES);
    jobs_screen(&mut app);

    run_command(&mut app, "job-move");

    assert_eq!(said(&app), Some("要往哪邊移動，up、down"));
}

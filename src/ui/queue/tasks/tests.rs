//! One-off work on the jobs screen: listed above the queue, noted as it
//! goes, cancelled with the queue's key and refused the queue's others.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use crate::common::text::as_book;
use crate::epub::Written;
use bevy_app::App;
use bevy_input::keyboard::Key;
use plurimus::ui::Checked;
use rust_i18n::t;

use super::{TaskKind, Tasks};
use crate::ui::book::export::{Carried, Exporting};
use crate::ui::book::fetch::Fetching;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::queue::board::BoardRow;
use crate::ui::queue::jobs::Jobs;
use crate::ui::test_harness::{
    fetching, has_quit, headless_app, jobs_screen, opened_title, queue_text, read_text,
    run_command, said, settle, task_rows, voiced,
};
use plurimus::testing::{composed_frame, press_key};

const URL: &str = "https://news.example/typhoon";

/// The status column of the task listed `at`.
fn status(app: &App, at: usize) -> String {
    task_rows(app)[at][2].clone()
}

/// An export standing in flight, heard from through the end returned and
/// stopped through the flag.
fn exporting(app: &mut App) -> (Sender<Carried>, Arc<AtomicBool>) {
    let world = app.world_mut();
    let (exporting, says, stop) =
        Exporting::standing("小說.audio.epub", &mut world.resource_mut::<Tasks>());
    world.insert_resource(exporting);
    (says, stop)
}

/// The line of the frame `drawn` first appears on, its wide glyphs
/// spaced the way the frame spaces them.
fn line_of(frame: &str, drawn: &str) -> Option<usize> {
    let spaced = drawn
        .chars()
        .map(String::from)
        .collect::<Vec<_>>()
        .join(" ");
    frame.lines().position(|line| line.contains(&spaced))
}

/// Each kind is a row of its own, named by its kind and where it stands,
/// above the chapters queued.
#[test]
fn each_kind_is_listed_above_the_queue() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。");
    let _fetch = fetching(&mut app, URL);
    let _export = exporting(&mut app);
    app.world_mut()
        .resource_mut::<Tasks>()
        .start(TaskKind::Import {
            from: "/books/有聲.epub".into(),
        });

    jobs_screen(&mut app);

    let frame = composed_frame(&app);
    let kinds = [
        t!("jobs.kind.fetch"),
        t!("jobs.kind.export"),
        t!("jobs.kind.import"),
    ];
    let lines: Vec<Option<usize>> = kinds.iter().map(|kind| line_of(&frame, kind)).collect();
    let chapter = line_of(&frame, &t!("jobs.kind.speak"));
    assert!(lines.iter().all(Option::is_some), "{frame}");
    assert!(
        lines.iter().all(|line| *line < chapter),
        "a task is not above the chapter: {frame}"
    );
    assert!(line_of(&frame, "有聲").is_some(), "{frame}");
    assert!(
        (0..3).all(|at| status(&app, at) == t!("jobs.status.running")),
        "{:?}",
        task_rows(&app)
    );
}

/// The empty state is for a board listing nothing, so a task alone is
/// enough to take it away.
#[test]
fn a_task_alone_takes_the_empty_state_away() {
    let mut app = voiced(headless_app());
    let _export = exporting(&mut app);

    jobs_screen(&mut app);

    assert!(!composed_frame(&app).contains("沒 有 任 務"));
}

/// An export notes how far it has got through the sentences it located.
#[test]
fn an_export_notes_its_progress() {
    let mut app = voiced(headless_app());
    let (says, _stop) = exporting(&mut app);

    says.send(Carried::Clips(2, 5)).expect("listening");
    jobs_screen(&mut app);

    assert_eq!(task_rows(&app)[0][3], "2/5");
    assert!(composed_frame(&app).contains("2/5"));
}

/// Cancelled, a fetch is let go of: what its thread sends then reaches
/// nobody, and no page opens over the book.
#[test]
fn a_cancelled_fetch_opens_nothing() {
    let mut app = voiced(headless_app());
    read_text(&mut app, "原本在讀的一句話。");
    let says = fetching(&mut app, URL);
    jobs_screen(&mut app);

    run_command(&mut app, "job-cancel");
    let late = says.send(Ok(as_book("颱風來襲".to_owned(), "颱風登陸。".to_owned())));
    settle(&mut app);

    assert!(late.is_err(), "the late page still had a listener");
    assert_ne!(opened_title(&app), "颱風來襲");
    assert!(app.world().get_resource::<Fetching>().is_none());
    assert_eq!(status(&app, 0), t!("jobs.status.cancelled"));
}

/// Cancelled, an export's thread is told to stop and let go of.
#[test]
fn a_cancelled_export_is_told_to_stop() {
    let mut app = voiced(headless_app());
    let (says, stop) = exporting(&mut app);
    jobs_screen(&mut app);

    run_command(&mut app, "job-cancel");
    settle(&mut app);

    assert!(stop.load(Ordering::Relaxed), "the writer was not told");
    assert!(app.world().get_resource::<Exporting>().is_none());
    assert!(says.send(Carried::Clips(1, 1)).is_err());
    assert_eq!(status(&app, 0), t!("jobs.status.cancelled"));
}

/// A finished task stays listed as it ended until a book is opened, which
/// lets go of it; one still running stays.
#[test]
fn a_finished_task_stays_until_a_book_opens() {
    let mut app = voiced(headless_app());
    let says = fetching(&mut app, URL);
    let _export = exporting(&mut app);
    says.send(Err("http status: 403".to_owned()))
        .expect("listening");
    settle(&mut app);
    settle(&mut app);
    assert_eq!(status(&app, 0), t!("jobs.status.failed"));

    read_text(&mut app, "今天天氣很好。");

    let left = task_rows(&app);
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0][1], t!("jobs.kind.export"));
}

/// A fetch that opens its page is listed as done over the book it opened.
#[test]
fn a_fetch_that_opened_its_page_is_listed_as_done() {
    let mut app = voiced(headless_app());
    let says = fetching(&mut app, URL);

    says.send(Ok(as_book("颱風來襲".to_owned(), "颱風登陸。".to_owned())))
        .expect("listening");
    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風來襲");
    assert_eq!(status(&app, 0), t!("jobs.status.done"));
}

/// One-off work has no place in the queue, so starting, holding and
/// moving one is refused, saying so.
#[test]
fn a_task_row_refuses_all_but_cancel() {
    let mut app = voiced(headless_app());
    let _export = exporting(&mut app);
    jobs_screen(&mut app);

    for line in ["job-start", "job-pause", "job-move up"] {
        run_command(&mut app, line);
        assert_eq!(said(&app), Some(&*t!("jobs.task-only-cancelled")), "{line}");
    }
    assert_eq!(status(&app, 0), t!("jobs.status.running"));
}

/// Chosen together, the job is held and the task refused.
#[test]
fn a_task_chosen_with_a_job_is_refused_and_the_job_held() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。你好世界。我很好。他也好。");
    let _export = exporting(&mut app);
    jobs_screen(&mut app);
    check_every_row(&mut app);

    run_command(&mut app, "job-pause");

    assert_eq!(said(&app), Some(&*t!("jobs.task-only-cancelled")));
    assert_eq!(
        app.world().resource::<Jobs>().rows()[0].status().label(),
        t!("jobs.status.paused")
    );
    assert_eq!(status(&app, 0), t!("jobs.status.running"));
}

/// Checks every row the board has drawn, the way the table's own key
/// does.
fn check_every_row(app: &mut App) {
    let world = app.world_mut();
    let drawn: Vec<_> = world
        .query_filtered::<bevy_ecs::prelude::Entity, bevy_ecs::prelude::With<BoardRow>>()
        .iter(world)
        .collect();
    for row in drawn {
        world.entity_mut(row).insert(Checked);
    }
    settle(app);
}

/// Leaving stops an import as much as an export, so quitting during one
/// asks first, naming it.
#[test]
fn quitting_during_an_import_asks_naming_it() {
    let mut app = headless_app();
    app.world_mut()
        .resource_mut::<Tasks>()
        .start(TaskKind::Import {
            from: "/books/有聲.epub".into(),
        });

    run_command(&mut app, "quit");
    settle(&mut app);

    assert!(!has_quit(&app), "it quit without asking");
    assert!(app.world().resource::<Confirm>().is_asking());
    let frame = composed_frame(&app);
    assert!(frame.contains("匯 入"), "{frame}");

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(has_quit(&app), "confirming did not quit");
}

/// A written export is listed as done, the toast saying the rest.
#[test]
fn a_finished_export_is_listed_as_done() {
    let mut app = voiced(headless_app());
    let (says, _stop) = exporting(&mut app);

    says.send(Carried::Ended(Ok(Written::default())))
        .expect("listening");
    settle(&mut app);

    assert_eq!(status(&app, 0), t!("jobs.status.done"));
    assert!(app.world().get_resource::<Exporting>().is_none());
}

/// An answer is waited on until it lands, read as lost once its thread
/// has gone without a word, and as cancelled once its task is: whatever
/// the thread sends after that is not taken.
#[test]
fn an_answer_is_heard_once_and_not_after_a_cancel() {
    use super::{Answer, Heard};

    let mut tasks = Tasks::default();
    let fetch = || TaskKind::Fetch {
        url: "https://example.org/".to_owned(),
    };
    let (answer, says) = Answer::<u8>::standing(tasks.start(fetch()));
    assert!(matches!(answer.heard(&tasks), Heard::Waiting));
    says.send(7).expect("listening");
    assert!(matches!(answer.heard(&tasks), Heard::Answered(7)));
    drop(says);
    assert!(matches!(answer.heard(&tasks), Heard::Lost));

    let task = tasks.start(fetch());
    let (answer, says) = Answer::<u8>::standing(task);
    tasks.cancel(task);
    says.send(7).expect("listening");
    assert!(matches!(answer.heard(&tasks), Heard::Cancelled));
}

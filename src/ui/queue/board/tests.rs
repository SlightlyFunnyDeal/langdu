//! What the jobs board shows, and how its columns are laid out.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::layout::Constraint;
use plurimus::ui::Checked;
use rust_i18n::t;

use super::BoardRow;
use super::JobsRoot;
use crate::ui::book::export::Exporting;
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::layout::CURSOR;
use crate::ui::queue::jobs::{JobStatus, Jobs};
use crate::ui::queue::tasks::Tasks;
use crate::ui::test_harness::{
    answer_speech, fixture_book, headless_app, headless_book_app, holder, is_open, job_progress,
    jobs_screen, line_with, open_paste, queue_text, run_command, said, settle, translate_text,
    voiced,
};
use plurimus::testing::{composed_frame, press_key, send_paste};

/// An empty queue says how to put something in it, rather than
/// showing a header over nothing.
#[test]
fn an_empty_queue_says_how_to_queue_something() {
    let mut app = voiced(headless_app());
    jobs_screen(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains("沒 有 任 務"), "{frame}");
    assert!(frame.contains("queue-chapter"), "{frame}");

    press_key(&mut app, Key::Escape);
    queue_text(&mut app, "今天天氣很好。");
    jobs_screen(&mut app);
    assert!(!composed_frame(&app).contains("沒 有 任 務"));
}

/// A queue longer than the box keeps its column names in view with the
/// cursor on its last row, each over the cells it names.
#[test]
fn the_column_names_stay_over_a_scrolled_queue() {
    let chapters = ["今天天氣很好。"; 30];
    let mut app = voiced(headless_book_app(Some(fixture_book(&chapters))));
    run_command(&mut app, "queue-book");
    jobs_screen(&mut app);
    press_key(&mut app, Key::End);
    settle(&mut app);

    let frame = composed_frame(&app);
    let column_in =
        |wanted: &str, line: &str| (line.find(wanted)).map(|at| line[..at].chars().count());
    let names = line_with(&frame, "狀 態");
    let last = (frame.lines().rev())
        .find(|line| line.contains("0/1"))
        .unwrap_or_else(|| panic!("no rows: {frame}"));
    let cursor = column_in(CURSOR, last).expect("the cursor on the last row");
    let title = cursor + CURSOR.chars().count();
    assert_eq!(column_in("章", names), Some(title), "{frame}");
    for (name, cell) in [("狀 態", "等 待"), ("進 度", "0/1")] {
        assert_eq!(column_in(name, names), column_in(cell, last), "{frame}");
    }
}

/// The table is laid out again by what its rows hold: a status wider
/// than its column's name is drawn whole.
#[test]
fn a_status_wider_than_its_heading_is_drawn_whole() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。你好世界。");
    jobs_screen(&mut app);

    run_command(&mut app, "job-pause");
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("已 暫 停"), "{frame}");
}

/// The short columns are as wide as the longest English they hold,
/// which is longer than the Chinese: "Translate" and "Waiting, 12 not
/// done" did not fit the widths that suited 翻譯 and 等待.
#[test]
fn english_statuses_and_kinds_fit_their_columns() {
    let header = [
        t!("jobs.column.chapter", locale = "en"),
        t!("jobs.column.kind", locale = "en"),
        t!("jobs.column.status", locale = "en"),
        t!("jobs.column.progress", locale = "en"),
    ]
    .map(std::borrow::Cow::into_owned);
    let rows = english_rows();

    let widths = super::widths(&header, &rows);

    for row in &rows {
        for column in 1..row.len() {
            let needed = crate::ui::text::display_width(&row[column]);
            assert!(
                matches!(widths[column], Constraint::Length(given) if given >= needed),
                "{} does not fit {:?}",
                row[column],
                widths[column]
            );
        }
    }
}

/// A row for every status a job can be in, unmet or not, in English.
fn english_rows() -> Vec<[String; 4]> {
    let kinds = [
        t!("jobs.kind.speak", locale = "en"),
        t!("jobs.kind.translate", locale = "en"),
    ];
    let statuses = [
        t!("jobs.status.waiting", locale = "en"),
        t!("jobs.status.running", locale = "en"),
        t!("jobs.status.paused", locale = "en"),
        t!("jobs.status.done", locale = "en"),
        t!("jobs.status.failed", locale = "en"),
    ];
    statuses
        .iter()
        .flat_map(|status| {
            let unmet = t!(
                "jobs.status.unmet",
                locale = "en",
                status = status,
                count = 12
            );
            [status.clone().into_owned(), unmet.into_owned()]
        })
        .zip(kinds.iter().cycle())
        .map(|(status, kind)| {
            let progress = "120/120".to_owned();
            [
                "第一章".to_owned(),
                kind.clone().into_owned(),
                status,
                progress,
            ]
        })
        .collect()
}

/// The screen is what the queue is for: a reader who cannot see what
/// the device is doing cannot pause or take back any of it.
#[test]
fn a_queued_chapter_is_a_row_saying_where_it_stands() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。你好世界。");

    jobs_screen(&mut app);

    let frame = composed_frame(&app);
    assert!(
        frame.contains("處 理 中") || frame.contains("等 待"),
        "{frame}"
    );
    assert!(frame.contains("0/2") || frame.contains("1/2"), "{frame}");
}

/// A row counts against the cache, so it moves as clips land rather
/// than only when the queue does.
#[test]
fn a_row_counts_what_has_been_spoken() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。你好世界。");
    let before = job_progress(&mut app, 0);

    answer_speech(&mut app);
    answer_speech(&mut app);

    assert_eq!(before.0, 0, "something was spoken before the voice ran");
    assert_eq!(job_progress(&mut app, 0), (2, 2));
    assert_eq!(
        app.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Done
    );
}

/// A job says which model it is waiting on, since a chapter may be
/// queued for both and the two are worked one after the other.
#[test]
fn a_row_names_the_kind_of_work_it_is() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, "今天天氣很好。");

    jobs_screen(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("翻 譯"), "{frame}");
}

/// A task listed before any chapter is queued does not keep the cursor
/// once one is: the queue's keys act on the chapter without a ↓ first.
#[test]
fn the_cursor_starts_on_the_first_chapter_below_the_tasks() {
    let mut app = voiced(headless_app());
    let world = app.world_mut();
    let (exporting, _says, _stop) =
        Exporting::standing("小說.audio.epub", &mut world.resource_mut::<Tasks>());
    world.insert_resource(exporting);
    settle(&mut app);
    queue_text(&mut app, "今天天氣很好。你好世界。我很好。他也好。");
    jobs_screen(&mut app);

    run_command(&mut app, "job-pause");

    assert_eq!(said(&app), None, "the task row was chosen");
    assert_eq!(
        app.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Paused
    );
}

/// A task the reader moved onto keeps the cursor while its row is redrawn
/// for each note, so `x` cancels the task rather than the chapter below.
#[test]
fn a_task_under_the_cursor_stays_under_it_as_its_note_changes() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。你好世界。我很好。他也好。");
    let world = app.world_mut();
    let (exporting, _says, _stop) =
        Exporting::standing("小說.audio.epub", &mut world.resource_mut::<Tasks>());
    world.insert_resource(exporting);
    jobs_screen(&mut app);
    press_key(&mut app, Key::ArrowUp);
    settle(&mut app);

    let task = app
        .world()
        .resource::<Tasks>()
        .rows()
        .next()
        .expect("the export")
        .id();
    let queued = app.world().resource::<Jobs>().rows().len();
    for done in 1..=3 {
        app.world_mut()
            .resource_mut::<Tasks>()
            .note(task, format!("{done}/5"));
        settle(&mut app);
    }
    run_command(&mut app, "job-cancel");

    assert!(!app.world().resource::<Tasks>().is_running(task));
    assert_eq!(app.world().resource::<Jobs>().rows().len(), queued);
}

/// A row checked before the board is redrawn is still checked after it,
/// so a key meant for the checked rows does not fall to the cursor's.
#[test]
fn a_checked_row_stays_checked_as_a_task_is_noted() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。你好世界。我很好。他也好。");
    let world = app.world_mut();
    let (exporting, _says, _stop) =
        Exporting::standing("小說.audio.epub", &mut world.resource_mut::<Tasks>());
    world.insert_resource(exporting);
    jobs_screen(&mut app);
    run_command(&mut app, "job-pause");
    settle(&mut app);
    let world = app.world_mut();
    let chapter = world
        .query::<(Entity, &BoardRow)>()
        .iter(world)
        .find(|(_, row)| matches!(row, BoardRow::Job(_)))
        .map(|(entity, _)| entity)
        .expect("the chapter's row");
    world.entity_mut(chapter).insert(Checked);

    let task = world
        .resource::<Tasks>()
        .rows()
        .next()
        .expect("the export")
        .id();
    world.resource_mut::<Tasks>().note(task, "1/5".to_owned());
    settle(&mut app);
    press_key(&mut app, Key::ArrowUp);
    settle(&mut app);
    run_command(&mut app, "job-start");

    assert_ne!(
        app.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Paused,
        "the checked chapter was not started: {:?}",
        said(&app)
    );
}

/// The jobs' tab opens over the page and Esc gives the page back its keys.
#[test]
fn the_jobs_open_over_the_page_and_esc_closes_them() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。");
    jobs_screen(&mut app);
    assert!(is_open::<JobsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Jobs);

    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!is_open::<JobsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Reader);
}

/// The row of `job`, as the board has drawn it.
fn row_of(app: &mut App, job: crate::ui::queue::jobs::JobId) -> Option<Entity> {
    let world = app.world_mut();
    world
        .query::<(Entity, &BoardRow)>()
        .iter(world)
        .find(|(_, row)| **row == BoardRow::Job(job))
        .map(|(entity, _)| entity)
}

/// A row checked is still what a command means once the board is closed,
/// from the palette, and is checked again when it opens.
#[test]
fn a_checked_row_outlives_the_board_closing() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, "今天天氣很好。");
    run_command(&mut app, "translate-chapter");
    jobs_screen(&mut app);
    let second = app.world().resource::<Jobs>().rows()[1].id();
    let row = row_of(&mut app, second).expect("the second job's row");
    app.world_mut().entity_mut(row).insert(Checked);
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    run_command(&mut app, "job-pause");

    let statuses: Vec<JobStatus> = (app.world().resource::<Jobs>().rows().iter())
        .map(crate::ui::queue::jobs::Job::status)
        .collect();
    assert_ne!(
        statuses[0],
        JobStatus::Paused,
        "the cursor's row was paused"
    );
    assert_eq!(statuses[1], JobStatus::Paused);
    jobs_screen(&mut app);
    let row = row_of(&mut app, second).expect("the second job's row");
    assert!(
        app.world().get::<Checked>(row).is_some(),
        "the check was lost"
    );
}

/// A book opened from over the jobs is read at once, the jobs closed with
/// the overlay it was opened in.
#[test]
fn a_book_opened_over_the_jobs_closes_them() {
    let mut app = voiced(headless_app());
    jobs_screen(&mut app);
    open_paste(&mut app);
    send_paste(&mut app, "你好。");
    run_command(&mut app, "import-load");
    settle(&mut app);

    assert!(!is_open::<JobsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Reader);
}

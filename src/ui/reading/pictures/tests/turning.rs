//! Moving onto and past a picture: the arrows across one between
//! paragraphs, a chapter that opens on one, and a cover.

use bevy_app::App;
use bevy_input::keyboard::Key;

use super::*;
use crate::ui::queue::jobs::{Job, JobStatus, Jobs};
use crate::ui::test_harness::{
    answer_speech, chapter, focused_span, last_row, page_index, said, voiced,
};
use crate::ui::voice::playback::ClipFinished;
use crate::ui::voice::transport::Transport;
use plurimus::testing::{character, press_key};

/// A book opening on a cover that is only a picture, with a chapter of
/// text after it.
fn opened_on_a_cover() -> App {
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter_with("", "cover.png"), chapter_showing("one.png")],
        images: vec![
            carried("cover.png", png(4, 4, RED)),
            carried("one.png", png(4, 4, RED)),
        ],
        ..Book::default()
    }));
    settle(&mut app);
    app
}

/// A cover holds no word, but it is a page like any other, so every way
/// on from a page leaves it in one press.
#[test]
fn a_cover_that_is_only_a_picture_is_turned_past() {
    for line in ["page-next", "chapter-next"] {
        let mut app = opened_on_a_cover();
        run_command(&mut app, line);
        settle(&mut app);
        assert_eq!(chapter(&app), 1, "{line}");
    }
    for key in [Key::ArrowRight, Key::ArrowDown] {
        let mut app = opened_on_a_cover();
        press_key(&mut app, key.clone());
        settle(&mut app);
        assert_eq!(chapter(&app), 1, "{key:?}");
    }
}

/// The text before a picture in [`a_picture_between_paragraphs`], a few
/// lines that fit a page with room to spare.
pub(super) fn before() -> String {
    "前面的文字。".repeat(12)
}

/// The text after it, one line.
pub(super) const AFTER: &str = "後面的文字。後面的文字。後面的文字。";

/// A chapter of a paragraph, a picture and a paragraph, laid out as three
/// pages, the picture alone on the second.
pub(super) fn a_picture_between_paragraphs() -> App {
    let before = before();
    let mut chapter = Chapter::from_text(format!("{before}\n{AFTER}"));
    chapter
        .blocks
        .insert(1, picture_at("plate.png", before.len() + 1));
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter],
        images: vec![carried("plate.png", png(400, 400, RED))],
        ..Book::default()
    }));
    settle(&mut app);
    app
}

/// Where the focused word starts.
fn focused_at(app: &App) -> usize {
    focused_span(app).expect("a word is focused").start
}

/// An arrow across the lines turns onto a page that is only a picture, as
/// a page key does, and the next goes on to the text after it.
#[test]
fn an_arrow_turns_onto_a_picture_and_on_past_it() {
    let mut app = a_picture_between_paragraphs();
    assert_eq!(page_index(&app), 0, "the fixture opens on its text");

    for _ in 0..20 {
        if page_index(&app) != 0 {
            break;
        }
        press_key(&mut app, Key::ArrowDown);
    }
    assert_eq!(page_index(&app), 1, "the picture was passed over");
    assert!(focused_at(&app) < before().len(), "the focus left its page");

    press_key(&mut app, Key::ArrowDown);
    assert_eq!(page_index(&app), 2);
    assert!(focused_at(&app) > before().len(), "the focus stayed behind");
}

/// Turning back off a picture an arrow turned onto leaves the focus on the
/// line it was on, rather than at the top of its page.
#[test]
fn an_arrow_back_off_a_picture_keeps_the_line() {
    let mut app = a_picture_between_paragraphs();
    for _ in 0..20 {
        if page_index(&app) != 0 {
            break;
        }
        press_key(&mut app, Key::ArrowDown);
    }
    let left_on = focused_at(&app);

    press_key(&mut app, Key::ArrowUp);

    assert_eq!((page_index(&app), focused_at(&app)), (0, left_on));
}

/// Back the other way, the picture is turned to before the text before it,
/// which the focus enters at its last line, as crossing any page does.
#[test]
fn an_arrow_back_turns_onto_a_picture_and_on_past_it() {
    let mut app = a_picture_between_paragraphs();
    run_command(&mut app, "page-next");
    run_command(&mut app, "page-next");
    settle(&mut app);
    assert_eq!(page_index(&app), 2, "the fixture has no third page");

    press_key(&mut app, Key::ArrowUp);
    assert_eq!(page_index(&app), 1, "the picture was passed over");

    press_key(&mut app, Key::ArrowUp);
    assert_eq!(page_index(&app), 0);
    let at = focused_at(&app);
    // Two lines of 36 characters on the test screen; the second starts half way.
    assert!(
        at >= before().len() / 2,
        "the focus is not on the last line"
    );
    assert!(at < before().len(), "the focus stayed behind");
}

/// A chapter of one sentence, then one that opens on a picture before its
/// text, the picture alone on its first page.
pub(super) fn before_a_chapter_opening_on_a_picture() -> App {
    let mut opening = Chapter::from_text(AFTER.to_owned());
    opening.blocks.insert(0, picture_at("plate.png", 0));
    let mut app = headless_book_app(Some(Book {
        chapters: vec![Chapter::from_text("前面一章。".to_owned()), opening],
        images: vec![carried("plate.png", png(400, 400, RED))],
        ..Book::default()
    }));
    settle(&mut app);
    app
}

/// A chapter opening on a picture shows it first, as a book does its
/// cover, and the first arrow on turns to the text, which a page laid out
/// again keeps to.
#[test]
fn a_chapter_opening_on_a_picture_shows_it_first() {
    let mut app = before_a_chapter_opening_on_a_picture();

    run_command(&mut app, "chapter-next");
    settle(&mut app);
    assert_eq!((chapter(&app), page_index(&app)), (1, 0));

    press_key(&mut app, Key::ArrowDown);
    assert_eq!(page_index(&app), 1, "the text was not turned to");

    app.insert_resource(TerminalSize::new(70, 24));
    settle(&mut app);
    let pages = app
        .world()
        .resource::<crate::ui::reading::page::Pages>()
        .count();
    assert_eq!(pages, 2, "the new layout put the picture beside the text");
    assert_eq!(page_index(&app), 1, "a new layout went back to the picture");
}

/// A voice that rests on no picture keeps to the text it reads as it reads
/// on into such a chapter, whose page is the voice's to turn.
#[test]
fn a_voice_reading_into_a_chapter_opening_on_a_picture_keeps_to_its_text() {
    let mut app = voiced(before_a_chapter_opening_on_a_picture());
    change_setting(&mut app, &Setting::PicturePause(false));
    press_key(&mut app, character(' '));
    assert!(app.world().resource::<Transport>().is_reading());

    app.world_mut().write_message(ClipFinished);
    settle(&mut app);

    assert_eq!((chapter(&app), page_index(&app)), (1, 1));
}

/// What acts on a word is still refused on a cover, for the page rather
/// than as though nothing were open.
#[test]
fn a_word_command_on_a_cover_says_the_page_has_no_text() {
    let mut app = opened_on_a_cover();

    run_command(&mut app, "sentence-next");

    assert_eq!(said(&app), Some("此頁沒有文字"));
}

/// The keys that leave a cover are hinted on it, where a hint row that
/// held none would leave the reader no way to know they work.
#[test]
fn the_keys_that_leave_a_cover_are_hinted_on_it() {
    let app = opened_on_a_cover();
    let hints = last_row(&app);

    assert!(hints.contains("PgDn/PgUp"), "{hints}");
    assert!(hints.contains("目 錄"), "{hints}");
}

/// A cover has nothing to speak, so its job is done at once and holds up
/// nothing queued behind it.
#[test]
fn a_cover_queued_is_done_at_once_and_the_book_goes_on() {
    let mut alone = voiced(opened_on_a_cover());
    run_command(&mut alone, "queue-chapter");
    settle(&mut alone);
    assert_eq!(
        alone.world().resource::<Jobs>().rows()[0].status(),
        JobStatus::Done
    );

    let mut app = voiced(opened_on_a_cover());
    run_command(&mut app, "queue-book");
    for _ in 0..4 {
        answer_speech(&mut app);
    }

    let statuses: Vec<_> = app
        .world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .map(Job::status)
        .collect();
    assert_eq!(statuses, [JobStatus::Done, JobStatus::Done]);
}

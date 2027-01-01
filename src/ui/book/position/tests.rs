use bevy_app::AppExit;
use bevy_input::keyboard::Key;

use super::*;
use crate::client::fixtures::set_time;
use crate::ui::test_harness::{
    answer_speech, fixture_book, focused, focused_span, headless_reading_app, read_text,
    run_command, settle, voiced,
};
use crate::ui::voice::playback::Player;
use crate::ui::voice::transport::Transport;
use plurimus::testing::{character, press_key};

/// A directory the process is the only writer of, so a test needs no
/// environment and leaves nothing behind.
fn own_dir(named: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("langdu-{}-{named}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn two_chapters() -> Book {
    fixture_book(&["今天天氣很好。你好世界。", "我們去公園走走。"])
}

#[test]
fn a_book_with_no_chapters_is_remembered_of_nothing() {
    let bookmarks = Bookmarks::for_book(Some(own_dir("empty")), &Book::default(), None);

    bookmarks.remember(
        Place {
            chapter: 0,
            offset: 0,
        },
        &Opened::default(),
    );

    assert_eq!(bookmarks.remembered(), None);
}

#[test]
fn a_session_with_nowhere_to_write_remembers_nothing() {
    let bookmarks = Bookmarks::for_book(None, &two_chapters(), None);

    bookmarks.remember(
        Place {
            chapter: 1,
            offset: 3,
        },
        &Opened::default(),
    );

    assert_eq!(bookmarks.remembered(), None);
}

/// The whole of it, end to end: a reader leaves a book part way
/// through and the next session opens where they left it.
#[test]
fn a_book_reopens_where_it_was_left() {
    let dir = own_dir("resume");

    let mut app = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut app);
    run_command(&mut app, "chapter-next");
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    let left_on = focused_span(&app);
    app.world_mut().write_message(AppExit::Success);
    settle(&mut app);

    let mut resumed = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut resumed);

    assert_eq!(resumed.world().resource::<Opened>().index(), 1);
    assert_eq!(focused_span(&resumed), left_on);
    let _ = std::fs::remove_dir_all(dir);
}

/// A book opened in a session is remembered under its own name, not
/// the one the session started with, and reopened where it was left.
#[test]
fn a_book_opened_in_session_is_remembered_as_itself() {
    let dir = own_dir("in-session");
    let text = "今天天氣很好。你好世界。";

    let mut app = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    read_text(&mut app, text);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    let left_on = focused_span(&app);
    app.world_mut().write_message(AppExit::Success);
    settle(&mut app);

    let mut started = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut started);
    let started_on = focused_span(&started).map(|span| span.start);
    assert_eq!(
        started_on,
        Some(0),
        "the session's first book took the text's place"
    );
    let mut again = headless_reading_app(None, Some(dir.clone()));
    read_text(&mut again, text);
    settle(&mut again);

    assert_eq!(focused_span(&again), left_on);
    let _ = std::fs::remove_dir_all(dir);
}

/// Opening another book puts this one down, which is leaving it as
/// much as quitting is, so where it was left is written then.
#[test]
fn a_book_put_down_for_another_remembers_where_it_was_left() {
    let dir = own_dir("put-down");
    let mut app = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut app);
    press_key(&mut app, Key::ArrowRight);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    let left_on = focused_span(&app);

    read_text(&mut app, "別的書。");
    settle(&mut app);
    let mut again = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut again);

    assert_eq!(focused_span(&again), left_on);
    let _ = std::fs::remove_dir_all(dir);
}

/// Two bookmarks written in one frame share a time, so the book open
/// is the one listed first rather than whichever sorts first by name.
#[test]
fn the_book_open_heads_the_shelf_over_one_written_with_it() {
    let dir = own_dir("shelf-tie");
    let when = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let mut books = [fixture_book(&["甲書。"]), fixture_book(&["乙書。"])];
    books[0].title = "a".to_owned();
    books[1].title = "z".to_owned();
    let origins = [
        PathBuf::from("/a/first.txt"),
        PathBuf::from("/z/second.txt"),
    ];
    let opened = books
        .each_ref()
        .map(|book| Opened::opened_at(book.clone(), 0));
    for ((book, origin), opened) in books.iter().zip(&origins).zip(&opened) {
        let bookmarks = Bookmarks::for_book(Some(dir.clone()), book, Some(origin.clone()));
        bookmarks.remember(
            Place {
                chapter: 0,
                offset: 0,
            },
            opened,
        );
        set_time(&bookmarks.file().expect("a file"), when);
    }

    let open = Bookmarks::for_book(Some(dir.clone()), &books[1], Some(origins[1].clone()));
    let shelf = Shelf::scanned(&open);

    let listed: Vec<_> = shelf
        .books()
        .iter()
        .map(|book| book.origin.clone())
        .collect();
    assert_eq!(listed, [origins[1].clone(), origins[0].clone()]);
    let _ = std::fs::remove_dir_all(dir);
}

/// Another book's bookmark is not this one's, which is what naming
/// them by their own text buys.
#[test]
fn one_books_place_is_not_anothers() {
    let dir = own_dir("apart");
    let mut app = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut app);
    run_command(&mut app, "chapter-next");
    settle(&mut app);

    let other = headless_reading_app(
        Some(fixture_book(&["別的書。", "另一章。"])),
        Some(dir.clone()),
    );

    assert_eq!(other.world().resource::<Opened>().index(), 0);
    let _ = std::fs::remove_dir_all(dir);
}

const TOP: Place = Place {
    chapter: 0,
    offset: 0,
};

/// `text` as a book, remembered at its top under `dir` as read from
/// `origin`: its bookmarks, open on it.
fn left(dir: &Path, text: &str, origin: &str) -> Bookmarks {
    let book = fixture_book(&[text]);
    let bookmarks = Bookmarks::for_book(Some(dir.to_owned()), &book, Some(origin.into()));
    assert!(bookmarks.remember(TOP, &Opened::opened_at(book, 0)));
    bookmarks
}

/// A saved word opens its book at the word, before the reader has been
/// followed anywhere in it: the chapter it was left in is still returned to
/// where it was left.
#[test]
fn a_book_opened_at_a_word_remembers_where_it_was_left() {
    let dir = own_dir("left-before");
    let left_at = Place {
        chapter: 1,
        offset: 3,
    };
    let opened = Opened::opened_at(two_chapters(), 1);
    Bookmarks::for_book(Some(dir.clone()), &two_chapters(), None).remember(left_at, &opened);

    let mut bookmarks = Bookmarks::for_book(Some(dir.clone()), &two_chapters(), None);
    bookmarks.leave(left_at.chapter);

    assert_eq!(bookmarks.left_in(left_at.chapter), Some(left_at.offset));
    let _ = std::fs::remove_dir_all(dir);
}

/// A bookmark that cannot be written whole leaves the one there was: what
/// stands in its way here is a directory where it is written beside.
#[test]
fn a_write_that_fails_leaves_the_bookmark_as_it_was() {
    let dir = own_dir("whole");
    let bookmarks = left(&dir, "甲書。", "/a.txt");
    let file = bookmarks.file().expect("a file");
    std::fs::create_dir(file.with_extension("partial")).expect("something in the way");

    let moved = Place {
        chapter: 0,
        offset: 3,
    };
    let opened = Opened::opened_at(fixture_book(&["甲書。"]), 0);

    assert!(!bookmarks.remember(moved, &opened), "it was written over");
    assert_eq!(bookmarks.remembered(), Some(TOP));
    let _ = std::fs::remove_dir_all(dir);
}

/// What a write cut short leaves beside a bookmark is no book read before.
#[test]
fn a_bookmark_cut_short_is_not_listed() {
    let dir = own_dir("cut-short");
    let file = left(&dir, "甲書。", "/a.txt").file().expect("a file");
    std::fs::copy(&file, file.with_extension("partial")).expect("a partial");

    assert_eq!(recent_books(&dir).len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

/// An origin whose text changed has a bookmark for each, and is listed once:
/// by the text that is open even where the other was written in the same
/// instant, with both bookmarks, between other books as it stood.
#[test]
fn an_origin_whose_text_changed_is_listed_once() {
    let dir = own_dir("one-origin");
    let when = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let all = [
        left(&dir, "甲書。", "/a.txt"),
        left(&dir, "甲書改過了。", "/a.txt"),
        left(&dir, "乙書。", "/b.txt"),
    ];
    let files = all.each_ref().map(|each| each.file().expect("a file"));
    for file in &files {
        set_time(file, when);
    }

    for (open, other) in [(0, 1), (1, 0)] {
        let shelf = Shelf::scanned(&all[open]);

        let listed: Vec<_> = (shelf.books().iter())
            .map(|book| (book.origin.as_path(), book.files.clone()))
            .collect();
        let both = vec![files[open].clone(), files[other].clone()];
        assert_eq!(
            listed,
            [
                (Path::new("/a.txt"), both),
                (Path::new("/b.txt"), vec![files[2].clone()]),
            ]
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The two chapters, remembered under `dir`, with the voice on the second
/// sentence and the focus still on the first.
fn reading_the_second_sentence(dir: &Path) -> bevy_app::App {
    let mut app = voiced(headless_reading_app(
        Some(two_chapters()),
        Some(dir.to_owned()),
    ));
    settle(&mut app);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    assert_eq!(app.world().resource::<Transport>().sounding_from(), Some(1));
    app
}

/// The focus stays where play was pressed while the voice reads on, so
/// the sentence reached is where the reader is.
#[test]
fn a_book_left_while_it_is_read_aloud_reopens_at_the_sentence_reached() {
    let dir = own_dir("sounding");
    let mut app = reading_the_second_sentence(&dir);

    app.world_mut().write_message(AppExit::Success);
    settle(&mut app);
    let mut resumed = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut resumed);

    assert_eq!(focused(&resumed), Some("你好"));
    let _ = std::fs::remove_dir_all(dir);
}

/// A reading held is one the reader may have looked away from, and where
/// they look is where they are.
#[test]
fn a_book_left_with_the_reading_held_reopens_on_the_focus() {
    let dir = own_dir("held");
    let mut app = reading_the_second_sentence(&dir);
    press_key(&mut app, character(' '));
    settle(&mut app);
    run_command(&mut app, "sentence-previous");
    settle(&mut app);
    let left_on = focused_span(&app);
    assert_eq!(left_on.as_ref().map(|span| span.start), Some(0));

    app.world_mut().write_message(AppExit::Success);
    settle(&mut app);
    let mut resumed = headless_reading_app(Some(two_chapters()), Some(dir.clone()));
    settle(&mut resumed);

    assert_eq!(focused_span(&resumed), left_on);
    let _ = std::fs::remove_dir_all(dir);
}

/// A page writes a place down as it is read, but no more often than it is
/// told; the installed reader waits until the chapter or the book is left.
#[test]
fn a_place_is_due_once_it_has_moved_and_the_time_has_gone_by() {
    let every = Some(Duration::from_secs(2));
    let start = Instant::now();
    let after = |millis| start + Duration::from_millis(millis);
    let place = |offset| Some(Place { chapter: 0, offset });
    let mut bookmarks = Bookmarks::default();
    assert!(!bookmarks.is_due(start, every), "there is no place yet");

    bookmarks.at = place(3);
    assert!(bookmarks.is_due(start, every), "the first is due at once");
    assert!(!bookmarks.is_due(start, None), "the installed reader waits");

    (bookmarks.written, bookmarks.written_at) = (bookmarks.at, Some(start));
    assert!(!bookmarks.is_due(after(5000), every), "it has not moved");
    bookmarks.at = place(6);
    assert!(!bookmarks.is_due(after(1999), every), "it is too soon");
    assert!(bookmarks.is_due(after(2000), every));
}

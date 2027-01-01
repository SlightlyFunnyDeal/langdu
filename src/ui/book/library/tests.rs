//! Coming back to a chapter left this session, and the ways in that land
//! where they always did.

mod between;
mod crossing;

use bevy_app::App;
use bevy_input::keyboard::Key;

use crate::reader::{Book, TocEntry};
use crate::ui::book::position::Bookmarks;
use crate::ui::test_harness::{
    answer_speech, chapter, fixture_book, focused, headless_book_app, press_burst, read_text,
    run_command, said, settle, voiced,
};
use crate::ui::voice::playback::Player;
use plurimus::testing::{character, press_key};

const FIRST: &str = "今天天氣很好。你好世界。";

/// Three chapters, listed by their starts and then by the second sentence
/// of the first.
fn listed_book() -> Book {
    let entry = |label: &str, chapter, offset| TocEntry {
        label: label.to_owned(),
        depth: 0,
        chapter,
        offset,
    };
    Book {
        contents: vec![
            entry("第一章", 0, 0),
            entry("第二章", 1, 0),
            entry("第三章", 2, 0),
            entry("問候", 0, FIRST.find("你好").expect("a second sentence")),
        ],
        ..fixture_book(&[FIRST, "我們去公園走走。", "再見。"])
    }
}

/// That book, open with the focus moved on to 天氣.
fn part_way() -> App {
    let mut app = voiced(headless_book_app(Some(listed_book())));
    settle(&mut app);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    assert_eq!(focused(&app), Some("天氣"));
    app
}

fn run(app: &mut App, line: &str) {
    run_command(app, line);
    settle(app);
}

fn go_back(app: &mut App) {
    press_key(app, character('b'));
    settle(app);
}

/// Chooses the contents row at `row`, counted from zero.
fn choose_row(app: &mut App, row: usize) {
    press_key(app, character('t'));
    settle(app);
    press_key(app, Key::Home);
    for _ in 0..row {
        press_key(app, Key::ArrowDown);
    }
    press_key(app, Key::Enter);
    settle(app);
}

#[test]
fn a_chapter_key_returns_to_the_word_left() {
    let mut app = part_way();

    run(&mut app, "chapter-next");
    assert_eq!(
        focused(&app),
        Some("我"),
        "one not visited opens at its top"
    );
    run(&mut app, "chapter-previous");

    assert_eq!((chapter(&app), focused(&app)), (0, Some("天氣")));
}

#[test]
fn a_contents_row_naming_a_chapters_start_returns_to_the_word_left() {
    let mut app = part_way();

    choose_row(&mut app, 2);
    assert_eq!((chapter(&app), focused(&app)), (2, Some("再")));
    choose_row(&mut app, 0);

    assert_eq!((chapter(&app), focused(&app)), (0, Some("天氣")));
}

/// Its own row, chosen while it is open, is the way to its first line, even
/// for a chapter returned to.
#[test]
fn the_open_chapters_row_goes_to_its_top() {
    let mut app = part_way();
    run(&mut app, "chapter-next");
    run(&mut app, "chapter-previous");
    assert_eq!(focused(&app), Some("天氣"));

    choose_row(&mut app, 0);

    assert_eq!(focused(&app), Some("今天"));
}

#[test]
fn a_contents_row_pointing_into_a_chapter_wins_over_where_it_was_left() {
    let mut app = part_way();
    run(&mut app, "chapter-next");

    choose_row(&mut app, 3);

    assert_eq!((chapter(&app), focused(&app)), (0, Some("你好")));
}

#[test]
fn a_chapter_read_off_its_end_opens_at_its_top() {
    let mut app = part_way();

    run(&mut app, "page-next");
    assert_eq!(chapter(&app), 1);
    run(&mut app, "chapter-previous");

    assert_eq!((chapter(&app), focused(&app)), (0, Some("今天")));
}

/// Finishing a chapter forgets where it was left before that, too.
#[test]
fn a_chapter_the_voice_read_to_its_end_opens_at_its_top() {
    let mut app = part_way();
    run(&mut app, "chapter-next");
    run(&mut app, "chapter-previous");
    run(&mut app, "sentence-next");
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);

    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    settle(&mut app);
    assert_eq!(chapter(&app), 1, "the voice stopped at the boundary");
    run(&mut app, "chapter-previous");

    assert_eq!((chapter(&app), focused(&app)), (0, Some("今天")));
}

/// The place is followed once a frame, so the chapter finished is still the
/// one last followed when the next key of the same frame leaves another.
#[test]
fn a_chapter_finished_and_the_next_left_in_one_frame_stays_forgotten() {
    let mut app = part_way();

    press_burst(&mut app, [Key::PageDown, character(']')]);
    settle(&mut app);
    assert_eq!(chapter(&app), 2);
    choose_row(&mut app, 0);

    assert_eq!((chapter(&app), focused(&app)), (0, Some("今天")));
}

/// The focus stays where play was pressed, so the sentence the voice had
/// reached is where the chapter was left.
#[test]
fn a_chapter_left_while_it_is_read_aloud_returns_to_the_sentence_reached() {
    let mut app = part_way();
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    assert_eq!(focused(&app), Some("天氣"), "the focus followed the voice");

    run(&mut app, "chapter-next");
    run(&mut app, "chapter-previous");

    assert_eq!((chapter(&app), focused(&app)), (0, Some("你好")));
}

/// A chapter returned to and paged out of in one frame: the place in the one
/// passed through is not carried into the one arrived at.
#[test]
fn a_place_passed_through_in_one_frame_is_let_go_of() {
    let mut app = part_way();
    run(&mut app, "chapter-next");
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    run(&mut app, "chapter-previous");

    press_burst(&mut app, [character(']'), Key::PageDown]);
    settle(&mut app);

    assert_eq!((chapter(&app), focused(&app)), (2, Some("再")));
}

#[test]
fn another_book_starts_with_nothing_remembered() {
    let mut app = part_way();
    run(&mut app, "chapter-next");
    read_text(&mut app, "別的書。");
    settle(&mut app);

    assert_eq!(app.world().resource::<Bookmarks>().left_in(0), None);
}

/// Each jump is gone back from in turn, the last first, to the word the
/// reader was on; a chapter turned to is no jump.
#[test]
fn b_goes_back_through_the_jumps() {
    let mut app = part_way();
    choose_row(&mut app, 1);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    assert_eq!((chapter(&app), focused(&app)), (1, Some("們")));
    choose_row(&mut app, 3);
    assert_eq!((chapter(&app), focused(&app)), (0, Some("你好")));
    run(&mut app, "chapter-next");
    run(&mut app, "chapter-next");

    go_back(&mut app);
    assert_eq!((chapter(&app), focused(&app)), (1, Some("們")));
    go_back(&mut app);
    assert_eq!((chapter(&app), focused(&app)), (0, Some("天氣")));

    go_back(&mut app);
    assert_eq!((chapter(&app), focused(&app)), (0, Some("天氣")));
    assert_eq!(said(&app), Some("沒有可返回的位置"));
}

/// The open chapter chosen again goes to its top, where the reader is: going
/// back from there would seem to do nothing.
#[test]
fn a_jump_that_went_nowhere_is_passed_over() {
    let mut app = part_way();
    choose_row(&mut app, 1);
    choose_row(&mut app, 1);

    go_back(&mut app);

    assert_eq!((chapter(&app), focused(&app)), (0, Some("天氣")));
}

/// The focus stays where play was pressed, so the sentence the voice had
/// reached is where the jump was made from.
#[test]
fn a_jump_made_while_it_is_read_aloud_goes_back_to_the_sentence_reached() {
    let mut app = part_way();
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);

    choose_row(&mut app, 2);
    go_back(&mut app);

    assert_eq!((chapter(&app), focused(&app)), (0, Some("你好")));
}

/// A place in one book names nothing in the next.
#[test]
fn a_jump_in_another_book_is_not_gone_back_from() {
    let mut app = part_way();
    choose_row(&mut app, 1);
    read_text(&mut app, "別的書。");
    settle(&mut app);

    go_back(&mut app);

    assert_eq!(said(&app), Some("沒有可返回的位置"));
}

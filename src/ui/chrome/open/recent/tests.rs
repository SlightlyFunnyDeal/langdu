//! The books read before: what is listed, when the list is read again,
//! how a row opens its book, and what a row says of it.

use bevy_app::App;
use bevy_ecs::prelude::{Entity, With};
use bevy_input::keyboard::Key;
use plurimus::ui::ComputedWidgetArea;

use super::{RecentList, RecentRow};
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::open::RecentOverlay;
use crate::ui::test_harness::{
    choose_file, clear_shelved, click_at, confirm, headless_reading_app, holder, is_open,
    open_overlay, reading, settle, shelved_file, temp_dir,
};
use plurimus::testing::{character, composed_frame, press_key};

/// Opens the books read before, by their key.
pub(super) fn open_recent(app: &mut App) {
    press_key(app, character('r'));
    settle(app);
    assert!(is_open::<RecentOverlay>(app));
    assert_eq!(holder(app), Holder::Recent);
}

/// The rows of the list of books read before.
fn recent_rows(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut rows = world.query_filtered::<Entity, With<RecentRow>>();
    rows.iter(world).collect()
}

/// A book opened is remembered with where it came from, so the next
/// session lists it, opens its picker beside it, and opens it again.
#[test]
fn a_book_read_before_is_listed_and_opens_again() {
    let book = shelved_file(
        "recent-book",
        "短文.txt",
        "今天天氣很好。你好世界。".as_bytes(),
    );
    let positions = temp_dir("recent-positions");
    let mut first = headless_reading_app(None, Some(positions.clone()));
    choose_file(&mut first, &book);
    settle(&mut first);

    let mut app = headless_reading_app(None, Some(positions.clone()));
    open_overlay(&mut app);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("短 文 .txt"),
        "the picker opened elsewhere, or its list is not drawn: {frame}"
    );
    press_key(&mut app, Key::Escape);
    open_recent(&mut app);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("剛 才"),
        "the row does not say when: {frame}"
    );
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert_eq!(reading(&app).document().text(), "今天天氣很好。你好世界。");
    assert!(!is_open::<RecentOverlay>(&mut app));
    clear_shelved(&book);
    let _ = std::fs::remove_dir_all(positions);
}

/// The bookmarks are read again only once one is written: a book read in
/// the session joins the list, and a second look with nothing read between
/// does not read them again, so a bookmark written behind the session's
/// back is not listed.
#[test]
fn the_list_is_read_again_only_after_a_book_is_read() {
    let book = shelved_file("recent-session", "短文.txt", "你好世界。".as_bytes());
    let positions = temp_dir("recent-session-positions");
    let mut app = headless_reading_app(None, Some(positions.clone()));
    choose_file(&mut app, &book);
    settle(&mut app);

    open_recent(&mut app);
    assert_eq!(
        recent_rows(&mut app).len(),
        1,
        "the book read was not listed"
    );
    press_key(&mut app, Key::Escape);
    std::fs::write(
        positions.join("0123456789abcdef"),
        "0 0\n/books/後來.txt\n後來\n",
    )
    .expect("a bookmark written behind the session's back");
    open_recent(&mut app);

    assert_eq!(recent_rows(&mut app).len(), 1, "the list was read again");
    clear_shelved(&book);
    let _ = std::fs::remove_dir_all(positions);
}

/// A session that has written no bookmark lists what it read at start,
/// and reads the directory no second time to show it.
#[test]
fn a_session_that_writes_no_bookmark_reads_the_list_once() {
    let positions = temp_dir("recent-once-positions");
    std::fs::create_dir_all(&positions).expect("a temporary directory");
    let mut app = headless_reading_app(None, Some(positions.clone()));
    settle(&mut app);
    std::fs::write(
        positions.join("0123456789abcdef"),
        "0 0\n/books/後來.txt\n後來\n",
    )
    .expect("a bookmark written behind the session's back");

    open_recent(&mut app);

    assert!(
        recent_rows(&mut app).is_empty(),
        "the directory was read again"
    );
    let _ = std::fs::remove_dir_all(positions);
}

/// An article's one chapter is called as the article is, so its row names it
/// once; a book's row says which chapter it was left in.
#[test]
fn a_row_says_a_chapter_only_where_it_is_not_the_title() {
    for chapter in ["颱風", "第一章"] {
        let positions = temp_dir("recent-named-once");
        std::fs::create_dir_all(&positions).expect("a temporary directory");
        std::fs::write(
            positions.join("0123456789abcdef"),
            format!("0 0\n/books/a.txt\n颱風\n{chapter}"),
        )
        .expect("a bookmark");
        let mut app = headless_reading_app(None, Some(positions.clone()));
        open_recent(&mut app);

        let frame = composed_frame(&app).replace(' ', "");
        assert_eq!(frame.matches("颱風").count(), 1, "{frame}");
        assert_eq!(frame.matches(chapter).count(), 1, "{frame}");
        let _ = std::fs::remove_dir_all(positions);
    }
}

/// One click on a book read before puts the cursor on it, and a second
/// opens it.
#[test]
fn a_book_read_before_opens_on_a_second_click() {
    let older = shelved_file("recent-click-older", "舊文.txt", "你好世界。".as_bytes());
    let newer = shelved_file(
        "recent-click-newer",
        "新文.txt",
        "今天天氣很好。".as_bytes(),
    );
    let positions = temp_dir("recent-click-positions");
    for book in [&older, &newer] {
        let mut before = headless_reading_app(None, Some(positions.clone()));
        choose_file(&mut before, book);
        settle(&mut before);
    }

    let mut app = headless_reading_app(None, Some(positions.clone()));
    open_recent(&mut app);
    let world = app.world_mut();
    let mut lists = world.query_filtered::<&ComputedWidgetArea, With<RecentList>>();
    let list = lists.single(world).expect("the list is spawned").0;
    click_at(&mut app, list.x + 2, list.y + 1);
    settle(&mut app);
    assert!(is_open::<RecentOverlay>(&mut app), "one click opened it");
    assert_eq!(holder(&mut app), Holder::Recent);

    click_at(&mut app, list.x + 2, list.y + 1);
    settle(&mut app);
    assert_eq!(reading(&app).document().text(), "你好世界。");
    assert!(!is_open::<RecentOverlay>(&mut app));
    clear_shelved(&older);
    clear_shelved(&newer);
    let _ = std::fs::remove_dir_all(positions);
}

/// A bookmark written before bookmarks said where a book came from has
/// nothing to open it by, so it is not offered.
#[test]
fn a_bookmark_that_names_no_origin_is_not_listed() {
    let positions = temp_dir("recent-old");
    std::fs::create_dir_all(&positions).expect("a temporary directory");
    std::fs::write(positions.join("0123456789abcdef"), "1 4").expect("an old bookmark");
    let mut app = headless_reading_app(None, Some(positions.clone()));
    open_recent(&mut app);

    assert!(composed_frame(&app).contains("還 沒 有 讀 過 的 書"));
    let _ = std::fs::remove_dir_all(positions);
}

/// A file changed between two readings is one row, and `x` forgets both its
/// places: one left would be the row again at the next start.
#[test]
fn a_changed_file_is_one_row_and_x_forgets_all_of_it() {
    let book = shelved_file("recent-changed", "短文.txt", "你好世界。".as_bytes());
    let positions = temp_dir("recent-changed-positions");
    for text in ["你好世界。", "你好，新世界。"] {
        std::fs::write(&book, text).expect("the file changed");
        let mut app = headless_reading_app(None, Some(positions.clone()));
        choose_file(&mut app, &book);
        settle(&mut app);
    }
    let places = || std::fs::read_dir(&positions).expect("the places").count();
    assert_eq!(places(), 2);

    let mut app = headless_reading_app(None, Some(positions.clone()));
    open_recent(&mut app);
    assert_eq!(recent_rows(&mut app).len(), 1);
    press_key(&mut app, character('x'));
    confirm(&mut app);

    assert_eq!(places(), 0);
    clear_shelved(&book);
    let _ = std::fs::remove_dir_all(positions);
}

//! Going back to the book before the open one, once the jumps within it are
//! used up.

use std::path::Path;

use bevy_app::App;
use bevy_input::keyboard::Key;

use super::{choose_row, go_back, listed_book, run};
use crate::client::kept::Kept;
use crate::common::text::as_book;
use crate::reader::{Book, Link};
use crate::ui::book::fetch::Fetching;
use crate::ui::book::kept::Copies;
use crate::ui::book::trail::Trail;
use crate::ui::chrome::news::NewsReach;
use crate::ui::test_harness::{
    chapter, choose_file, clear_shelved, fetching, fixture_session, focused, headless_app,
    headless_session_app, open_saved_word, opened_title, said, settle, shelved_file, temp_dir,
    until_gone,
};
use plurimus::testing::{character, press_key};

const ARTICLE: &str = "https://news.example/typhoon";
const LINKED: &str = "https://news.example/forecast";
const NOWHERE: Option<&str> = Some("沒有可返回的位置");

/// An article linking to `LINKED`.
fn article() -> Book {
    let link = Link {
        text: "氣象預報".to_owned(),
        url: LINKED.to_owned(),
    };
    Book {
        links: vec![link],
        ..as_book("颱風".to_owned(), "今天天氣很好。你好世界。".to_owned())
    }
}

/// `article()` open from `ARTICLE`, the focus moved on to 天氣, with copies
/// of it and of the page it links to kept under `dir`.
fn reading_the_article(dir: &Path) -> App {
    let kept = Kept::at(dir.join("articles"));
    kept.keep_text(ARTICLE, "颱風", "今天天氣很好。你好世界。");
    kept.keep_text(LINKED, "預報", "我們去公園走走。");
    let mut session = fixture_session(Some(dir.join("positions")));
    session.kept = Copies::new(Some(kept));
    session.origin = Some(ARTICLE.into());
    let mut app = headless_session_app(Some(article()), session);
    settle(&mut app);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    assert_eq!(focused(&app), Some("天氣"));
    app
}

fn open_page(app: &mut App, url: &str) {
    run(app, &format!("url-open {url}"));
}

/// A link followed is gone back from to the word the article was left on,
/// and going back is no way to the page again.
#[test]
fn b_goes_back_from_a_link_to_the_word_the_article_was_left_on() {
    let dir = temp_dir("back-from-link");
    let mut app = reading_the_article(&dir);
    press_key(&mut app, character('g'));
    settle(&mut app);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert_eq!(opened_title(&app), "預報");

    go_back(&mut app);
    assert_eq!((opened_title(&app), focused(&app)), ("颱風", Some("天氣")));

    go_back(&mut app);
    assert_eq!((opened_title(&app), said(&app)), ("颱風", NOWHERE));
    let _ = std::fs::remove_dir_all(dir);
}

/// The jumps within the open book are gone back from first.
#[test]
fn b_goes_back_within_the_book_before_it_goes_to_the_one_before() {
    let dir = temp_dir("back-within-first");
    let mut app = reading_the_article(&dir);
    let says = fetching(&mut app, LINKED);
    says.send(Ok(listed_book())).expect("a fetch waiting");
    settle(&mut app);
    choose_row(&mut app, 2);
    assert_eq!(chapter(&app), 2);

    go_back(&mut app);
    assert_eq!((chapter(&app), focused(&app)), (0, Some("今天")));
    assert_ne!(opened_title(&app), "颱風");

    go_back(&mut app);
    assert_eq!(opened_title(&app), "颱風");
    let _ = std::fs::remove_dir_all(dir);
}

/// A book opened again by hand is not gone back to: the one it was opened
/// from is.
#[test]
fn b_after_a_book_is_opened_again_by_hand_goes_to_the_one_between() {
    let dir = temp_dir("back-by-hand");
    let mut app = reading_the_article(&dir);
    open_page(&mut app, LINKED);
    open_page(&mut app, ARTICLE);

    go_back(&mut app);
    assert_eq!(opened_title(&app), "預報");
    go_back(&mut app);
    assert_eq!(opened_title(&app), "颱風");
    go_back(&mut app);
    assert_eq!((opened_title(&app), said(&app)), ("颱風", NOWHERE));
    let _ = std::fs::remove_dir_all(dir);
}

/// A file that is gone says why, leaves the book open, and is gone back to
/// once it is there again.
#[test]
fn b_to_a_file_that_is_gone_says_why_and_can_be_pressed_again() {
    let first = shelved_file("back-gone", "甲.txt", "今天天氣很好。".as_bytes());
    let other = shelved_file("back-gone-from", "乙.txt", "你好世界。".as_bytes());
    let mut app = headless_app();
    choose_file(&mut app, &first);
    choose_file(&mut app, &other);
    let away = first.with_extension("away");
    std::fs::rename(&first, &away).expect("moved away");
    let open = opened_title(&app).to_owned();

    go_back(&mut app);
    assert_eq!(opened_title(&app), open);
    assert!(said(&app).is_some_and(|said| said.contains("甲.txt")));

    std::fs::rename(&away, &first).expect("moved back");
    go_back(&mut app);
    assert_ne!(opened_title(&app), open);
    go_back(&mut app);
    assert_eq!(said(&app), NOWHERE);
    clear_shelved(&first);
    clear_shelved(&other);
}

/// A saved word opened from another book is gone back from to the book the
/// reader was in, rather than to where the word's own book was left; one of
/// the open book is a jump within it.
#[test]
fn b_goes_back_from_a_saved_word_to_the_book_the_reader_was_in() {
    let dir = temp_dir("back-from-word");
    let mut app = reading_the_article(&dir);
    press_key(&mut app, character('s'));
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    let left_on = focused(&app).map(str::to_owned);
    assert_ne!(left_on.as_deref(), Some("天氣"));

    open_saved_word(&mut app);
    assert_eq!(focused(&app), Some("天氣"));
    go_back(&mut app);
    assert_eq!(focused(&app), left_on.as_deref());

    open_page(&mut app, LINKED);
    open_saved_word(&mut app);
    assert_eq!((opened_title(&app), focused(&app)), ("颱風", Some("天氣")));
    go_back(&mut app);
    assert_eq!(opened_title(&app), "預報");
    let _ = std::fs::remove_dir_all(dir);
}

/// The file `b` could not open, opened by hand once it is there again, is
/// not taken for gone back to.
#[test]
fn a_book_opened_by_hand_after_b_failed_leaves_the_one_between() {
    let first = shelved_file("back-failed", "甲.txt", "今天天氣很好。".as_bytes());
    let other = shelved_file("back-failed-from", "乙.txt", "你好世界。".as_bytes());
    let mut app = headless_app();
    choose_file(&mut app, &first);
    choose_file(&mut app, &other);
    let between = opened_title(&app).to_owned();
    let away = first.with_extension("away");
    std::fs::rename(&first, &away).expect("moved away");
    go_back(&mut app);
    std::fs::rename(&away, &first).expect("moved back");

    choose_file(&mut app, &first);
    assert_ne!(opened_title(&app), between);
    go_back(&mut app);

    assert_eq!(opened_title(&app), between);
    clear_shelved(&first);
    clear_shelved(&other);
}

/// The article left for the page it links to, its own copy gone since.
fn on_the_link_with_no_way_back_kept(dir: &Path) -> App {
    let mut app = reading_the_article(dir);
    open_page(&mut app, LINKED);
    let kept = Kept::at(dir.join("articles"));
    kept.remove(&kept.find(ARTICLE).expect("a copy"));
    app
}

/// A page whose copy is gone is fetched, and is gone back to once it opens.
#[test]
fn b_to_a_page_whose_copy_is_gone_fetches_it() {
    let dir = temp_dir("back-fetched");
    let mut app = on_the_link_with_no_way_back_kept(&dir);
    let html = format!(
        "<html lang=\"zh-Hant\"><head><title>颱風</title></head><body><article>{}</article></body></html>",
        "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。</p>".repeat(4)
    );
    app.insert_resource(NewsReach::canned(&[(ARTICLE, &html)]));

    go_back(&mut app);
    until_gone::<Fetching>(&mut app);
    assert_eq!(opened_title(&app), "颱風");

    go_back(&mut app);
    assert_eq!((opened_title(&app), said(&app)), ("颱風", NOWHERE));
    let _ = std::fs::remove_dir_all(dir);
}

/// However many frames the fetch takes.
#[test]
fn a_page_gone_back_to_is_waited_for_while_it_is_fetched() {
    let dir = temp_dir("back-waited");
    let mut app = reading_the_article(&dir);
    open_page(&mut app, LINKED);
    let asked = app.world_mut().resource_mut::<Trail>().go_back();
    assert_eq!(asked.as_deref(), Some(Path::new(ARTICLE)));
    let says = fetching(&mut app, ARTICLE);
    settle(&mut app);

    says.send(Ok(article())).expect("a fetch waiting");
    settle(&mut app);
    assert_eq!(opened_title(&app), "颱風");
    go_back(&mut app);

    assert_eq!((opened_title(&app), said(&app)), ("颱風", NOWHERE));
    let _ = std::fs::remove_dir_all(dir);
}

/// A fetch that failed is let go of: the page opened by hand later leaves
/// the one between to go back to.
#[test]
fn a_page_opened_by_hand_after_its_fetch_failed_leaves_the_one_between() {
    let dir = temp_dir("back-fetch-failed");
    let mut app = on_the_link_with_no_way_back_kept(&dir);

    go_back(&mut app);
    until_gone::<Fetching>(&mut app);
    assert_eq!(opened_title(&app), "預報");
    Kept::at(dir.join("articles")).keep_text(ARTICLE, "颱風", "今天天氣很好。你好世界。");
    open_page(&mut app, ARTICLE);
    assert_eq!(opened_title(&app), "颱風");
    go_back(&mut app);

    assert_eq!(opened_title(&app), "預報");
    let _ = std::fs::remove_dir_all(dir);
}

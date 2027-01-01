use crate::client::kept::Kept;
use crate::common::text::as_book;
use crate::reader::{Book, Link};
use bevy_app::App;
use bevy_input::keyboard::Key;

use super::LinksRoot;
use crate::ui::book::kept::Copies;
use crate::ui::chrome::news::ReadLater;
use crate::ui::test_harness::{
    double_click_at, drawn_at, fetching, fixture_session, headless_book_app, headless_session_app,
    is_open, opened_title, said, settle, task_rows, temp_dir,
};
use plurimus::testing::{character, composed_frame, press_key};

/// A page nothing answers.
const NOWHERE: &str = "http://127.0.0.1:9/next";
const KEPT: &str = "https://news.example/kept";

fn link(text: &str, url: &str) -> Link {
    Link {
        text: text.to_owned(),
        url: url.to_owned(),
    }
}

/// An article linking to a page kept already, then to one nothing answers.
fn article() -> Book {
    Book {
        links: vec![link("颱風動態", KEPT), link("氣象署說明", NOWHERE)],
        ..as_book("颱風來襲".to_owned(), "颱風預計週三晚間登陸。".to_owned())
    }
}

/// The reader over `article()`, the copy of `KEPT` kept, with its links
/// listed.
fn listed(name: &str) -> App {
    let kept = Kept::at(temp_dir(name).join("articles"));
    kept.keep_text(KEPT, "颱風動態", "颱風已轉為中度颱風。");
    let mut session = fixture_session(None);
    session.kept = Copies::new(Some(kept));
    let mut app = headless_session_app(Some(article()), session);
    press_key(&mut app, character('g'));
    settle(&mut app);
    app
}

#[test]
fn g_on_a_text_without_links_is_refused() {
    let mut app = headless_book_app(Some(as_book("貼上".to_owned(), "一句話。".to_owned())));

    press_key(&mut app, character('g'));

    assert!(!is_open::<LinksRoot>(&mut app));
    assert_eq!(said(&app), Some("這篇沒有連結"));
}

/// Each link is a row of its text and the site it is on, in the order the
/// article names them, under a title counting them.
#[test]
fn g_lists_the_links_in_order_with_their_sites() {
    let app = listed("links-rows");

    let frame = composed_frame(&app);
    let rows: Vec<&str> = frame
        .lines()
        .filter(|line| line.contains("颱 風 動 態") || line.contains("氣 象 署 說 明"))
        .collect();
    assert_eq!(rows.len(), 2, "{frame}");
    assert!(rows[0].contains("颱 風 動 態") && rows[0].contains("news.example"));
    assert!(rows[1].contains("氣 象 署 說 明") && rows[1].contains("127.0.0.1"));
    assert!(frame.contains("連 結  · 2"), "{frame}");
}

#[test]
fn a_double_click_opens_the_link_it_lands_on() {
    let mut app = listed("links-clicked");
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);

    let (x, y) = drawn_at(&app, "颱風動態");
    double_click_at(&mut app, x, y);
    settle(&mut app);

    assert!(!is_open::<LinksRoot>(&mut app));
    assert_eq!(opened_title(&app), "颱風動態");
}

/// A link whose copy is kept opens from it at once, and the list goes.
#[test]
fn enter_opens_a_kept_link_at_once_and_closes_the_list() {
    let mut app = listed("links-kept");

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert_eq!(opened_title(&app), "颱風動態");
    assert!(!is_open::<LinksRoot>(&mut app));
}

/// One not kept is fetched as the next article, a row on the jobs.
#[test]
fn enter_fetches_a_link_not_kept() {
    let mut app = listed("links-fetch");

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);

    assert!(!is_open::<LinksRoot>(&mut app));
    let fetching = task_rows(&app);
    assert!(fetching.iter().any(|row| row[0] == NOWHERE), "{fetching:?}");
}

/// While a page is being fetched another is refused, and the list stays.
#[test]
fn enter_while_a_page_is_fetched_is_refused() {
    let mut app = listed("links-busy");
    let _says = fetching(&mut app, KEPT);

    press_key(&mut app, Key::Enter);

    assert!(is_open::<LinksRoot>(&mut app));
    assert_eq!(opened_title(&app), "颱風來襲");
}

fn is_saved(app: &App, url: &str) -> bool {
    app.world().resource::<ReadLater>().holds(url)
}

/// `l` saves the link in hand rather than the article it is listed over,
/// at once where its copy is kept, and leaves the list up.
#[test]
fn l_on_a_kept_link_saves_it_at_once() {
    let mut app = listed("links-save-kept");

    press_key(&mut app, character('l'));

    assert!(is_saved(&app, KEPT));
    assert_eq!(said(&app), Some("已存到稍後讀：颱風動態"));
    assert!(is_open::<LinksRoot>(&mut app));
    assert_eq!(opened_title(&app), "颱風來襲");
}

/// One not kept is fetched to be saved, without being opened.
#[test]
fn l_on_a_link_not_kept_fetches_it_to_save() {
    let mut app = listed("links-save-fetch");

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('l'));
    settle(&mut app);

    assert!(task_rows(&app).iter().any(|row| row[0] == NOWHERE));
    assert_eq!(opened_title(&app), "颱風來襲");
}

#[test]
fn l_on_a_link_already_saved_is_refused() {
    let mut app = listed("links-save-twice");

    press_key(&mut app, character('l'));
    press_key(&mut app, character('l'));

    assert_eq!(said(&app), Some("已經存在稍後讀"));
}

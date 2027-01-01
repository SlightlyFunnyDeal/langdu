mod listed_once;

use std::sync::mpsc::Sender;
use std::time::Duration;

use crate::client::kept::Kept;
use crate::client::news::default_feeds;
use crate::client::queue::job::{Belongs, Job};
use crate::client::settings::Setting;
use crate::common::text::as_book;
use crate::reader::Book;
use bevy_app::App;
use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;

use super::Saving;
use crate::ui::book::fetch::PageFetch;
use crate::ui::book::kept::Copies;
use crate::ui::book::kept::tests::{PICTURE, pictured_page};
use crate::ui::chrome::news::later::ReadLater;
use crate::ui::chrome::news::tests::{NOWHERE, answered, feed, opened};
use crate::ui::chrome::news::{NewsList, NewsReach, NewsRoot};
use crate::ui::chrome::overlay::Pick;
use crate::ui::queue::jobs::Jobs;
use crate::ui::queue::tasks::Tasks;
use crate::ui::test_harness::{
    change_setting, fixture_session, has_quit, headless_app, headless_session_app, is_open,
    opened_title, run_command, said, settle, temp_dir,
};
use plurimus::testing::{character, composed_frame, press_key};

/// The news's first item, which links to a page that never answers.
const TYPHOON: &str = "颱風登陸";

fn typhoon_page() -> String {
    format!("{NOWHERE}/3")
}

fn saved(app: &App) -> Vec<(String, String)> {
    app.world()
        .resource::<ReadLater>()
        .items()
        .iter()
        .map(|saved| (saved.url.clone(), saved.title.clone()))
        .collect()
}

fn saved_jobs(app: &App) -> Vec<Belongs> {
    app.world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .map(Job::belongs)
        .cloned()
        .collect()
}

/// Ticks until no save is being fetched or waiting.
fn saves_settled(app: &mut App) {
    for _ in 0..2000 {
        settle(app);
        let saving = app.world().resource::<Saving>();
        if saving.running.is_none() && saving.waiting.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the saves never ended");
}

/// A page saved has its pictures in its copy, where pictures are shown at all.
#[test]
fn a_saved_pages_pictures_are_fetched_where_they_are_shown() {
    let (html, picture) = pictured_page();
    for (is_shown, come) in [(true, 1), (false, 0)] {
        let kept = Kept::at(temp_dir("saving-pictured"));
        let mut app = answered(&[(TYPHOON, 3)], &[]);
        opened(&mut app);
        app.insert_resource(Copies::new(Some(kept.clone())));
        change_setting(&mut app, &Setting::Pictures(is_shown));
        app.insert_resource(NewsReach::canned(&[
            (&typhoon_page(), html.as_bytes()),
            (PICTURE, &picture),
        ]));

        press_key(&mut app, character('l'));
        saves_settled(&mut app);

        let copy = kept.find(&typhoon_page()).expect("a copy");
        let book = crate::client::kept::open(&copy).expect("it reads");
        assert_eq!(book.images.len(), come, "{is_shown}");
    }
}

/// A save of `url` standing in flight, answered by what the returned end
/// sends, which is what its thread would have done.
fn standing(app: &mut App, url: &str) -> Sender<Result<Book, String>> {
    let (page, says) = PageFetch::standing(url, &mut app.world_mut().resource_mut::<Tasks>());
    app.world_mut().resource_mut::<Saving>().running = Some(page);
    says
}

/// Lands the save of the typhoon's article, read from `url`.
fn landed(app: &mut App, url: &str) {
    let says = standing(app, url);
    let book = as_book(TYPHOON.to_owned(), "颱風今晚登陸。".to_owned());
    says.send(Ok(book)).expect("listening");
    for _ in 0..2 {
        settle(app);
    }
}

/// The news over a feed of `items`, the typhoon's page kept.
fn kept_typhoon(name: &str, items: &[(&str, i64)]) -> App {
    let kept = Kept::at(temp_dir(name).join("articles"));
    kept.keep_text(&typhoon_page(), TYPHOON, "颱風今晚登陸。");
    let mut session = fixture_session(None);
    session.kept = Copies::new(Some(kept));
    let mut app = headless_session_app(None, session);
    app.insert_resource(NewsReach::canned(&[(
        &default_feeds()[0].url,
        &feed(items),
    )]));
    opened(&mut app);
    app
}

/// A page that does not read is saved as its feed's text, and nothing is
/// opened: the news stays up and the book being read stays the book.
#[test]
fn l_saves_an_unreadable_page_as_its_feed_gave_it_without_opening_it() {
    let with_text = feed(&[(TYPHOON, 3)]).replacen(
        "</entry>",
        "<content type=\"html\">&lt;p&gt;颱風今晚登陸。&lt;/p&gt;</content></entry>",
        1,
    );
    let mut app = headless_app();
    app.insert_resource(NewsReach::canned(&[(&default_feeds()[0].url, &with_text)]));
    opened(&mut app);
    let reading = opened_title(&app).to_owned();

    press_key(&mut app, character('l'));
    saves_settled(&mut app);

    assert_eq!(saved(&app), [(typhoon_page(), TYPHOON.to_owned())]);
    assert_eq!(saved_jobs(&app), [Belongs::Saved(typhoon_page())]);
    assert!(is_open::<NewsRoot>(&mut app));
    assert_eq!(opened_title(&app), reading);
}

/// A page that does not read, with nothing from its feed to fall back on,
/// is not saved.
#[test]
fn l_on_a_page_with_nothing_to_fall_back_on_saves_nothing() {
    let mut app = answered(&[(TYPHOON, 3)], &[]);
    opened(&mut app);

    press_key(&mut app, character('l'));
    saves_settled(&mut app);

    assert_eq!(saved(&app), []);
    assert!(said(&app).is_some_and(|said| said.starts_with("沒有存到稍後讀")));
}

/// An item whose copy is kept is saved at once, with nothing fetched.
#[test]
fn l_on_a_kept_item_saves_it_at_once() {
    let mut app = kept_typhoon("later-kept", &[(TYPHOON, 3)]);

    press_key(&mut app, character('l'));

    assert_eq!(saved(&app), [(typhoon_page(), TYPHOON.to_owned())]);
    assert!(app.world().resource::<Saving>().running.is_none());
    assert_eq!(
        said(&app),
        Some(format!("已存到稍後讀：{TYPHOON}").as_str())
    );
}

/// Saves asked for while one is being fetched wait their turn, in the order
/// asked, and the same page is not asked for twice.
#[test]
fn saves_wait_their_turn_in_the_order_asked() {
    let mut app = answered(&[(TYPHOON, 3)], &[("股市大漲", 1)]);
    opened(&mut app);
    let says = standing(&mut app, "https://news.example/first");

    press_key(&mut app, character('l'));
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('l'));
    press_key(&mut app, character('l'));
    settle(&mut app);

    let waiting: Vec<String> = app
        .world()
        .resource::<Saving>()
        .waiting
        .iter()
        .map(|waiting| waiting.url.clone())
        .collect();
    assert_eq!(waiting, [format!("{NOWHERE}/1"), typhoon_page()]);
    assert_eq!(said(&app), Some("已經存在稍後讀"));
    says.send(Err("gone".to_owned())).expect("listening");
    settle(&mut app);
    let running = app.world().resource::<Saving>().running.as_ref();
    assert_eq!(
        running.map(|saving| saving.url.clone()),
        Some(format!("{NOWHERE}/1"))
    );
}

/// A page fetched for saving is saved and its voice queued, with the book
/// being read left open.
#[test]
fn a_fetched_page_is_saved_without_opening_it() {
    let mut app = headless_app();
    let reading = opened_title(&app).to_owned();
    let page = "https://news.example/typhoon";
    let says = standing(&mut app, page);

    let book = as_book(TYPHOON.to_owned(), "颱風今晚登陸。".to_owned());
    says.send(Ok(book)).expect("listening");
    settle(&mut app);

    assert_eq!(saved(&app), [(page.to_owned(), TYPHOON.to_owned())]);
    assert_eq!(saved_jobs(&app), [Belongs::Saved(page.to_owned())]);
    assert_eq!(opened_title(&app), reading);
}

/// In the reader, `l` saves the article open, and refuses a book that is no
/// page.
#[test]
fn l_in_the_reader_saves_the_open_page_and_refuses_a_paste() {
    let page = "https://news.example/typhoon";
    let kept = Kept::at(temp_dir("later-reader").join("articles"));
    kept.keep_text(page, TYPHOON, "颱風今晚登陸。");
    let mut session = fixture_session(None);
    session.kept = Copies::new(Some(kept));
    let mut app = headless_session_app(None, session);
    run_command(&mut app, &format!("url-open {page}"));
    settle(&mut app);

    press_key(&mut app, character('l'));

    assert_eq!(saved(&app), [(page.to_owned(), TYPHOON.to_owned())]);
    let mut pasted = headless_app();
    press_key(&mut pasted, character('l'));
    assert_eq!(said(&pasted), Some("只有網路文章能存到稍後讀"));
}

fn picked(app: &mut App) -> usize {
    let mut lists = app.world_mut().query_filtered::<&Pick, With<NewsList>>();
    lists.single(app.world()).expect("the news's list").at()
}

/// A save landing above the item in hand keeps that item in hand, so `l`
/// pressed down the news saves each item it was pressed on.
#[test]
fn a_save_landing_keeps_the_item_in_hand() {
    let mut app = answered(&[(TYPHOON, 3)], &[("股市大漲", 1)]);
    opened(&mut app);
    press_key(&mut app, Key::ArrowDown);

    landed(&mut app, "https://news.example/first");

    assert_eq!(picked(&mut app), 2);
}

/// Quitting drops the saves waiting as well as the one being fetched, so
/// the question names how many wait.
#[test]
fn quitting_with_saves_waiting_names_them() {
    let mut app = answered(&[(TYPHOON, 3)], &[("股市大漲", 1)]);
    opened(&mut app);
    let _says = standing(&mut app, "https://news.example/first");
    press_key(&mut app, character('l'));
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('l'));

    run_command(&mut app, "quit");
    settle(&mut app);

    assert!(!has_quit(&app), "it quit without asking");
    let frame = composed_frame(&app);
    // Wide characters take two cells, so the frame spaces them out.
    assert!(frame.contains("另 有  2"), "{frame}");
    assert!(frame.contains("等 著 存 到"), "{frame}");
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(has_quit(&app), "confirming did not quit");
}

//! The news overlay, driven the way a reader drives it, over feeds a test
//! answers for.

mod sources;

use std::fmt::Write as _;
use std::time::Duration;

use crate::client::news::default_feeds;
use bevy_app::App;
use bevy_input::keyboard::Key;
use jiff::{SignedDuration, Timestamp};

use super::{News, NewsFetch, NewsReach, NewsRoot};
use crate::client::news::parse;
use crate::ui::chrome::keys::Holder;
use crate::ui::queue::jobs::JobStatus;
use crate::ui::queue::tasks::{Task, Tasks};
use crate::ui::test_harness::{
    click_at, confirm, double_click_at, drawn_at, headless_app, holder, is_open, opened_title,
    run_command, said, settle, task_rows, touch_on,
};
use plurimus::testing::{character, composed_frame, press_key};

/// Where an item's page is: an address no test cans, so opening one fails at
/// once.
pub(super) const NOWHERE: &str = "http://127.0.0.1:9";

/// An Atom feed of `items`, each a headline and how many hours ago.
pub(super) fn feed(items: &[(&str, i64)]) -> String {
    let now = Timestamp::now();
    let entries = items
        .iter()
        .fold(String::new(), |mut entries, (title, hours)| {
            let at = now - SignedDuration::from_hours(*hours);
            let _ = write!(
                entries,
                "<entry><title>{title}</title><id>urn:{title}</id>\
             <link rel=\"alternate\" href=\"{NOWHERE}/{hours}\"/><updated>{at}</updated></entry>"
            );
            entries
        });
    format!(
        "<?xml version=\"1.0\"?><feed xmlns=\"http://www.w3.org/2005/Atom\"><title>t</title><id>urn:t</id>{entries}</feed>"
    )
}

/// The first two default feeds answered, the rest failing.
pub(super) fn answered(first: &[(&str, i64)], second: &[(&str, i64)]) -> App {
    let feeds = default_feeds();
    let mut app = headless_app();
    app.insert_resource(NewsReach::canned(&[
        (&feeds[0].url, &feed(first)),
        (&feeds[1].url, &feed(second)),
    ]));
    app
}

/// Ticks until the fetch has been heard from in full.
pub(super) fn fetched(app: &mut App) {
    for _ in 0..1000 {
        settle(app);
        if !app.world().contains_resource::<NewsFetch>() {
            settle(app);
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the fetch never ended");
}

/// `text` as the frame has it, each of its wide characters over two cells.
fn spaced(text: &str) -> String {
    text.chars().map(String::from).collect::<Vec<_>>().join(" ")
}

pub(super) fn shown(app: &App) -> Vec<String> {
    let news = app.world().resource::<News>();
    (0..news.shown_len())
        .filter_map(|row| news.shown(row))
        .map(|(_, item)| item.title.clone())
        .collect()
}

/// Opens the news and fetches every feed, as a reader does with `n` and `r`.
pub(super) fn opened(app: &mut App) {
    press_key(app, character('n'));
    settle(app);
    press_key(app, character('r'));
    fetched(app);
}

#[test]
fn n_opens_the_news_holding_the_keyboard() {
    let mut app = answered(&[], &[]);
    opened(&mut app);

    assert!(is_open::<NewsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::News);
}

/// Every source's items in one list, newest first, each marked as not yet
/// opened, its source named beside it.
#[test]
fn the_sources_merge_newest_first() {
    let mut app = answered(&[("颱風登陸", 3), ("燈會開幕", 30)], &[("股市大漲", 1)]);
    opened(&mut app);

    assert_eq!(shown(&app), ["股市大漲", "颱風登陸", "燈會開幕"]);
    let frame = composed_frame(&app);
    assert!(frame.contains("● 股 市 大 漲"), "{frame}");
    assert!(frame.contains(&spaced(&default_feeds()[1].name)), "{frame}");
}

/// A source that fails leaves the others listed, and the failures are
/// counted once the fetch is over.
#[test]
fn a_failing_source_leaves_the_rest() {
    let mut app = answered(&[("颱風登陸", 3)], &[]);
    opened(&mut app);

    assert_eq!(shown(&app), ["颱風登陸"]);
    let failing = default_feeds().len() - 2;
    assert_eq!(
        said(&app),
        Some(format!("{failing} 個新聞來源無法取得").as_str())
    );
}

/// Enter remembers the item as opened, puts the news away, and opens the
/// item's page as an article is.
#[test]
fn enter_opens_the_item_and_remembers_it() {
    let mut app = answered(&[("颱風登陸", 3)], &[("股市大漲", 1)]);
    opened(&mut app);

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(!is_open::<NewsRoot>(&mut app));
    let news = app.world().resource::<News>();
    assert!(news.is_seen("urn:颱風登陸"));
    assert!(!news.is_seen("urn:股市大漲"));
    let fetching = task_rows(&app);
    assert!(
        fetching.iter().any(|row| row[0] == format!("{NOWHERE}/3")),
        "{fetching:?}"
    );
}

/// A click picks and a second opens. For a finger, a tap opens the row in hand
/// and picks any other, which can then be saved for later instead.
#[test]
fn a_second_click_opens_the_item_or_a_tap_on_the_one_in_hand() {
    let is_seen = |app: &App, id| app.world().resource::<News>().is_seen(id);
    let mut app = answered(&[("颱風登陸", 3)], &[("股市大漲", 1)]);
    opened(&mut app);
    let (x, y) = drawn_at(&app, "颱風登陸");
    click_at(&mut app, x, y);
    assert!(is_open::<NewsRoot>(&mut app), "the first click opened it");
    double_click_at(&mut app, x, y);
    settle(&mut app);
    assert!(!is_open::<NewsRoot>(&mut app));
    assert!(is_seen(&app, "urn:颱風登陸"));

    let mut app = answered(&[("颱風登陸", 3)], &[("股市大漲", 1)]);
    touch_on(&mut app);
    opened(&mut app);
    let (x, y) = drawn_at(&app, "颱風登陸");
    click_at(&mut app, x, y);
    settle(&mut app);
    assert!(is_open::<NewsRoot>(&mut app), "the first tap opened it");
    click_at(&mut app, x, y);
    settle(&mut app);
    assert!(!is_open::<NewsRoot>(&mut app));
    assert!(is_seen(&app, "urn:颱風登陸"));
}

/// Tab narrows the list to one source at a time, named in the title, and
/// from the last back to all.
#[test]
fn tab_narrows_to_each_source_and_back() {
    let mut app = answered(&[("颱風登陸", 3)], &[("股市大漲", 1)]);
    opened(&mut app);

    press_key(&mut app, Key::Tab);
    settle(&mut app);
    assert_eq!(shown(&app), ["颱風登陸"]);
    press_key(&mut app, Key::Tab);
    settle(&mut app);
    assert_eq!(shown(&app), ["股市大漲"]);
    for _ in 2..default_feeds().len() {
        press_key(&mut app, Key::Tab);
    }
    press_key(&mut app, Key::Tab);
    settle(&mut app);
    assert_eq!(shown(&app), ["股市大漲", "颱風登陸"]);
}

/// Opening the news shows what the feeds last listed and fetches nothing:
/// only `r` does, however long ago the last fetch was.
#[test]
fn opening_the_news_fetches_nothing() {
    let mut app = answered(&[("颱風登陸", 3)], &[]);

    press_key(&mut app, character('n'));
    for _ in 0..20 {
        settle(&mut app);
        std::thread::sleep(Duration::from_millis(1));
    }

    assert!(is_open::<NewsRoot>(&mut app));
    assert!(!app.world().contains_resource::<NewsFetch>());
    assert_eq!(shown(&app), [] as [String; 0]);
}

/// r fetches again on demand, the list taking up what the feeds say now.
#[test]
fn r_fetches_again() {
    let mut app = answered(&[("颱風登陸", 3)], &[]);
    opened(&mut app);
    let feeds = default_feeds();
    app.insert_resource(NewsReach::canned(&[(
        &feeds[0].url,
        &feed(&[("颱風遠離", 1)]),
    )]));

    press_key(&mut app, character('r'));
    fetched(&mut app);

    assert_eq!(shown(&app), ["颱風遠離"]);
}

/// A second fetch is refused while one is under way.
#[test]
fn r_refuses_while_a_fetch_is_under_way() {
    let mut app = answered(&[("颱風登陸", 3)], &[]);
    opened(&mut app);
    let (standing, _says) = NewsFetch::standing(&mut app.world_mut().resource_mut::<Tasks>(), 2);
    app.insert_resource(standing);

    press_key(&mut app, character('r'));
    settle(&mut app);

    assert_eq!(said(&app), Some("新聞已在更新中"));
}

/// Ticks until no page is being fetched.
fn page_settled(app: &mut App) {
    for _ in 0..2000 {
        settle(app);
        if !app
            .world()
            .contains_resource::<crate::ui::book::fetch::Fetching>()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the page's fetch never ended");
}

/// An item whose page cannot be read opens as the text its feed carried;
/// one whose feed carried none leaves the reader where it was.
#[test]
fn an_unreadable_page_opens_as_its_feed_gave_it() {
    let with_text = feed(&[("颱風登陸", 3), ("燈會開幕", 30)]).replacen(
        "</entry>",
        "<content type=\"html\">&lt;p&gt;颱風今晚登陸。&lt;/p&gt;</content></entry>",
        1,
    );
    let feeds = default_feeds();
    let mut app = headless_app();
    app.insert_resource(NewsReach::canned(&[(&feeds[0].url, &with_text)]));
    opened(&mut app);

    press_key(&mut app, Key::Enter);
    page_settled(&mut app);
    assert_eq!(opened_title(&app), "颱風登陸");
    let text = app
        .world()
        .resource::<crate::ui::book::opened::Opened>()
        .book()
        .chapters[0]
        .text
        .clone();
    assert_eq!(text, "颱風今晚登陸。");

    press_key(&mut app, character('n'));
    settle(&mut app);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    page_settled(&mut app);
    assert_eq!(opened_title(&app), "颱風登陸");
}

/// A feed stopped following while the news is being fetched does not lend
/// its answer to the feed that moved into its place.
#[test]
fn a_fetch_landing_after_a_feed_is_removed_finds_its_own_feed() {
    let mut app = answered(&[("颱風登陸", 3)], &[("股市大漲", 1)]);
    opened(&mut app);
    let feeds = default_feeds();
    let (standing, says) = NewsFetch::standing(&mut app.world_mut().resource_mut::<Tasks>(), 2);
    app.insert_resource(standing);

    sources_tab(&mut app);
    press_key(&mut app, character('x'));
    confirm(&mut app);
    let removed_answer = parse(feed(&[("不該出現", 1)]).as_bytes());
    says.send((feeds[0].url.clone(), removed_answer))
        .expect("listening");
    let second_answer = parse(feed(&[("股市回檔", 1)]).as_bytes());
    says.send((feeds[1].url.clone(), second_answer))
        .expect("listening");
    drop(says);
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert_eq!(shown(&app), ["股市回檔"]);
}

/// Opens the settings on the Sources tab, over whatever stands.
fn sources_tab(app: &mut App) {
    run_command(app, "settings-open");
    settle(app);
    run_command(app, "tab-go 4");
    settle(app);
    settle(app);
}

/// The latest row of the kind called `kind` on the jobs, as they draw it.
pub(super) fn task_row(app: &App, kind: &str) -> Option<[String; 4]> {
    let tasks = app.world().resource::<Tasks>();
    tasks
        .rows()
        .map(Task::cells)
        .filter(|cells| cells[1] == kind)
        .last()
}

/// Cancels the latest task still running, as its row on the jobs would.
pub(super) fn cancel_latest(app: &mut App) {
    let task = (app.world().resource::<Tasks>().running())
        .map(Task::id)
        .last()
        .expect("a task running");
    app.world_mut().resource_mut::<Tasks>().cancel(task);
}

/// A refresh is a row on the jobs, named by how many feeds it asked,
/// noting how many have answered, and done once all have.
#[test]
fn a_refresh_is_a_row_on_the_jobs_noting_its_feeds() {
    let mut app = answered(&[], &[]);
    opened(&mut app);
    let feeds = default_feeds();
    let by_key = task_row(&app, "更新").expect("r listed its refresh");
    assert_eq!(by_key[0], format!("{} 個新聞來源", feeds.len()));
    assert_eq!(by_key[2], JobStatus::Done.label());
    let (standing, says) = NewsFetch::standing(&mut app.world_mut().resource_mut::<Tasks>(), 2);
    app.insert_resource(standing);

    let first = parse(feed(&[("颱風登陸", 1)]).as_bytes());
    says.send((feeds[0].url.clone(), first)).expect("listening");
    settle(&mut app);
    let row = task_row(&app, "更新").expect("listed");
    assert_eq!(row[0], "2 個新聞來源");
    assert_eq!(row[2], JobStatus::Running.label());
    assert_eq!(row[3], "1/2");

    let second = parse(feed(&[("股市大漲", 1)]).as_bytes());
    says.send((feeds[1].url.clone(), second))
        .expect("listening");
    drop(says);
    settle(&mut app);
    let row = task_row(&app, "更新").expect("still listed");
    assert_eq!(row[2], JobStatus::Done.label());
    assert_eq!(row[3], "2/2");
}

/// A refresh cancelled on the jobs keeps the feeds it had taken and takes
/// none after, saying nothing of them.
#[test]
fn a_cancelled_refresh_keeps_what_it_took() {
    let mut app = answered(&[], &[]);
    opened(&mut app);
    let feeds = default_feeds();
    let (standing, says) = NewsFetch::standing(&mut app.world_mut().resource_mut::<Tasks>(), 2);
    app.insert_resource(standing);
    let first = parse(feed(&[("颱風登陸", 1)]).as_bytes());
    says.send((feeds[0].url.clone(), first)).expect("listening");
    settle(&mut app);
    let said_before = said(&app).map(str::to_owned);

    cancel_latest(&mut app);
    let second = parse(feed(&[("股市大漲", 1)]).as_bytes());
    says.send((feeds[1].url.clone(), second))
        .expect("listening");
    drop(says);
    settle(&mut app);

    assert_eq!(shown(&app), ["颱風登陸"]);
    assert!(!app.world().contains_resource::<NewsFetch>());
    assert_eq!(said(&app).map(str::to_owned), said_before);
}

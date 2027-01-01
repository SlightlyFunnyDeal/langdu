//! The Sources tab: the feeds followed, taken off and added.

use std::time::SystemTime;

use super::*;
use crate::client::fixtures::set_time;
use crate::client::news::{Bodies, Feed, Listing};
use crate::ui::app::Session;
use crate::ui::chrome::news::adding::{FeedAdding, NewsAddRoot};
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    fixture_session, harness_dictionaries, headless_session_app, line_with, temp_dir,
};
use plurimus::testing::send_paste;

fn sources_shown(app: &App) -> Vec<String> {
    app.world()
        .resource::<News>()
        .sources()
        .iter()
        .map(|source| source.feed.name.clone())
        .collect()
}

fn followed(app: &App) -> Vec<String> {
    app.world()
        .resource::<Preferences>()
        .settings()
        .feeds
        .iter()
        .map(|feed| feed.name.clone())
        .collect()
}

/// The Sources tab lists the feeds followed, each by its address, and
/// holds the keyboard; the news itself lists items alone.
#[test]
fn the_sources_tab_lists_the_feeds() {
    let mut app = answered(&[("颱風登陸", 3)], &[("股市大漲", 1), ("燈會開幕", 2)]);
    sources_tab(&mut app);

    assert_eq!(holder(&mut app), Holder::Sources);
    let frame = composed_frame(&app);
    let address = &default_feeds()[1].url[..16];
    assert!(frame.contains(address), "{address}: {frame}");
    assert_eq!(sources_shown(&app).len(), default_feeds().len());
}

/// The Sources tab's row of the default feed at `at`, as the frame has it.
fn source_line(app: &App, at: usize) -> String {
    line_with(&composed_frame(app), &spaced(&default_feeds()[at].name)).to_owned()
}

/// A feed's row says when it was last fetched; one no fetch has ever
/// reached says why, and no time.
#[test]
fn a_fetched_feed_says_when() {
    let mut app = answered(&[("颱風登陸", 3)], &[]);
    opened(&mut app);
    sources_tab(&mut app);

    let (fetched, failed) = (source_line(&app, 1), source_line(&app, 2));
    assert!(fetched.contains("剛 才"), "{fetched}");
    assert!(failed.contains("無 法 取 得"), "{failed}");
    assert!(!failed.contains("剛 才"), "{failed}");
}

/// A feed kept from an earlier session says when it was fetched then, and
/// goes on saying it beside the reason once a refresh fails, since its
/// items are still those.
#[test]
fn a_kept_feed_says_when_it_was_fetched_last_session() {
    let dir = temp_dir("news-fetched-at");
    let bodies = Bodies::at(dir.clone());
    assert!(bodies.keep(&default_feeds()[1].url, feed(&[("股市大漲", 5)]).as_bytes()));
    let kept = std::fs::read_dir(&dir).expect("a directory").next();
    let kept = kept.expect("a body").expect("its entry").path();
    set_time(&kept, SystemTime::now() - Duration::from_hours(3));
    let mut app = headless_app();
    app.world_mut().resource_mut::<NewsReach>().bodies = Some(bodies);

    sources_tab(&mut app);
    let line = source_line(&app, 1);
    assert!(line.contains("3 小 時 前"), "{line}");
    assert!(!line.contains("無 法 取 得"), "{line}");

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    opened(&mut app);
    sources_tab(&mut app);
    let line = source_line(&app, 1);
    assert!(line.contains("無 法 取 得"), "{line}");
    assert!(line.contains("3 小 時 前"), "{line}");
}

/// x takes a feed off only on the feeds, after asking; the rest keep their
/// items, each still named by its own source.
#[test]
fn x_asks_then_stops_following_a_feed() {
    let mut app = answered(&[("颱風登陸", 3)], &[("股市大漲", 1)]);
    opened(&mut app);
    let feeds = default_feeds();

    press_key(&mut app, character('x'));
    settle(&mut app);
    assert_eq!(
        said(&app),
        Some("這裡只能移除稍後讀的文章；新聞來源在設定的「來源」分頁")
    );

    sources_tab(&mut app);
    press_key(&mut app, character('x'));
    confirm(&mut app);

    assert_eq!(followed(&app).len(), feeds.len() - 1);
    assert_eq!(sources_shown(&app)[0], feeds[1].name);
    assert_eq!(shown(&app), ["股市大漲"]);
    let news = app.world().resource::<News>();
    assert_eq!(
        news.shown(0).map(|(source, _)| source.feed.name.as_str()),
        Some(feeds[1].name.as_str())
    );
}

/// Taking a feed off writes the whole list to the settings file, which is
/// what keeps a default taken off from coming back.
#[test]
fn a_feed_taken_off_is_written_to_the_settings_file() {
    let file = temp_dir("news-feeds-file").join("config.toml");
    let session = Session {
        preferences: Preferences::new(
            crate::ui::test_harness::fixture_settings(),
            Some(file.clone()),
            harness_dictionaries(),
            crate::common::i18n::Locale::ZhHant,
            None,
        ),
        news: NewsReach::offline(),
        ..fixture_session(None)
    };
    let mut app = headless_session_app(None, session);
    opened(&mut app);

    sources_tab(&mut app);
    press_key(&mut app, character('x'));
    confirm(&mut app);

    let (settings, _) = crate::client::settings::read(&file);
    assert_eq!(settings.feeds.len(), default_feeds().len() - 1);
    assert_eq!(settings.feeds[0], default_feeds()[1]);
}

/// a stands a box an address is typed in; a site's page is followed by the
/// feed it names, called by the feed's own title, its items listed at once.
#[test]
fn a_follows_the_feed_a_sites_page_names() {
    let page = r#"<html><head><link rel="alternate" type="application/atom+xml" href="/feed"></head></html>"#;
    let site_feed = feed(&[("夜市開張", 2)]).replace("<title>t</title>", "<title>城市日報</title>");
    let mut app = headless_app();
    app.insert_resource(NewsReach::canned(&[
        ("https://city.example/", page),
        ("https://city.example/feed", &site_feed),
    ]));
    opened(&mut app);
    sources_tab(&mut app);

    press_key(&mut app, character('a'));
    settle(&mut app);
    assert_eq!(holder(&mut app), Holder::NewsAdd);
    send_paste(&mut app, "https://city.example/");
    press_key(&mut app, Key::Enter);
    for _ in 0..1000 {
        settle(&mut app);
        if followed(&app).last().map(String::as_str) == Some("城市日報") {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }

    assert!(!is_open::<NewsAddRoot>(&mut app));
    assert_eq!(followed(&app).last().map(String::as_str), Some("城市日報"));
    let feeds = &app.world().resource::<Preferences>().settings().feeds;
    assert_eq!(
        feeds.last().map(|feed| feed.url.as_str()),
        Some("https://city.example/feed")
    );
    assert!(shown(&app).contains(&"夜市開張".to_owned()));
    let news = app.world().resource::<News>();
    assert!(
        news.sources()
            .last()
            .is_some_and(|source| source.fetched_at.is_some())
    );
    assert_eq!(said(&app), Some("已追蹤 城市日報"));
    let row = task_row(&app, "追蹤").expect("listed on the jobs");
    assert_eq!(row[2], JobStatus::Done.label());
}

/// An address already followed is refused, and the box stays to be
/// corrected; Esc puts it away.
#[test]
fn an_address_already_followed_is_refused() {
    let mut app = answered(&[], &[]);
    opened(&mut app);
    sources_tab(&mut app);

    press_key(&mut app, character('a'));
    settle(&mut app);
    send_paste(&mut app, &default_feeds()[0].url);
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(is_open::<NewsAddRoot>(&mut app));
    assert_eq!(
        said(&app),
        Some(format!("已在追蹤 {}", default_feeds()[0].name).as_str())
    );
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert!(!is_open::<NewsAddRoot>(&mut app));
}

/// Stands a feed at `url` being found, listed on the jobs, answered by the
/// returned end.
fn following(app: &mut App, url: &str) -> std::sync::mpsc::Sender<Result<(Feed, Listing), String>> {
    let mut tasks = app.world_mut().resource_mut::<Tasks>();
    let (adding, says) = FeedAdding::standing(url, &mut tasks);
    app.insert_resource(adding);
    says
}

/// A feed's page parsed, which is what a found feed answers with.
fn found(name: &str) -> (Feed, Listing) {
    let listing = parse(feed(&[("夜市開張", 2)]).as_bytes()).expect("a listing");
    let found = Feed {
        name: name.to_owned(),
        url: "https://city.example/feed".to_owned(),
    };
    (found, listing)
}

/// A feed being found is a row on the jobs, named by its address, until it
/// answers; then it is followed and the row says it is done.
#[test]
fn a_feed_being_found_is_a_row_on_the_jobs() {
    let mut app = answered(&[], &[]);
    opened(&mut app);
    let says = following(&mut app, "https://city.example/");
    settle(&mut app);

    let row = task_row(&app, "追蹤").expect("listed");
    assert_eq!(row[0], "https://city.example/");
    assert_eq!(row[2], JobStatus::Running.label());

    says.send(Ok(found("城市日報"))).expect("listening");
    settle(&mut app);

    assert_eq!(followed(&app).last().map(String::as_str), Some("城市日報"));
    let row = task_row(&app, "追蹤").expect("still listed");
    assert_eq!(row[2], JobStatus::Done.label());
}

/// A feed cancelled on the jobs while it is found follows nothing, though
/// its thread answers, and says nothing.
#[test]
fn a_cancelled_follow_follows_nothing() {
    let mut app = answered(&[], &[]);
    opened(&mut app);
    let before = followed(&app);
    let says = following(&mut app, "https://city.example/");
    settle(&mut app);
    let said_before = said(&app).map(str::to_owned);
    cancel_latest(&mut app);

    says.send(Ok(found("城市日報"))).expect("listening");
    settle(&mut app);

    assert_eq!(followed(&app), before);
    assert!(!app.world().contains_resource::<FeedAdding>());
    assert_eq!(said(&app).map(str::to_owned), said_before);
}

/// A feed found at an address that leads to one followed already follows
/// nothing more, and its row says it failed.
#[test]
fn finding_a_feed_followed_already_fails_its_row() {
    let mut app = answered(&[], &[]);
    opened(&mut app);
    let followed_already = default_feeds()[0].clone();
    let says = following(&mut app, "https://city.example/");
    settle(&mut app);
    let before = followed(&app);

    let listing = parse(feed(&[("夜市開張", 2)]).as_bytes()).expect("a listing");
    says.send(Ok((followed_already, listing)))
        .expect("listening");
    settle(&mut app);

    assert_eq!(followed(&app), before);
    let row = task_row(&app, "追蹤").expect("listed");
    assert_eq!(row[2], JobStatus::Failed.label());
}

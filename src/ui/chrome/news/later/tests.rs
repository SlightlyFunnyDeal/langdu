mod in_step;
mod preparing;

use std::path::{Path, PathBuf};

use crate::client::fixtures::fixture_spoken;
use crate::client::kept::Kept;
use crate::client::news::{Later, default_feeds};
use crate::client::queue::job::{Belongs, Job};
use bevy_app::App;
use bevy_input::keyboard::Key;
use jiff::Timestamp;

use super::ReadLater;
use crate::ui::book::kept::Copies;
use crate::ui::chrome::news::tests::{feed, opened};
use crate::ui::chrome::news::{NewsReach, NewsRoot};
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::Jobs;
use crate::ui::test_harness::{
    confirm, fixture_session, headless_session_app, is_open, opened_title, said, settle,
    speech_double, temp_dir, voiced,
};
use crate::ui::voice::cache::ClipCache;
use plurimus::testing::{character, composed_frame, press_key};

const UNSPOKEN: &str = "https://news.example/unspoken";
const SPOKEN: &str = "https://news.example/spoken";
const UNKEPT: &str = "https://news.example/unkept";
const SENTENCES: [&str; 2] = ["颱風今晚登陸。", "各地嚴陣以待。"];

/// At start-up the list is read and the voice of each saved article not yet
/// wholly spoken is queued; one already spoken, or whose copy is gone,
/// queues nothing.
#[test]
fn start_up_queues_the_saved_articles_still_wanting_a_voice() {
    let dir = temp_dir("later-start");
    let kept = Kept::at(dir.join("articles"));
    let text = SENTENCES.concat();
    kept.keep_text(UNSPOKEN, "颱風", &text);
    kept.keep_text(SPOKEN, "颱風", &text.replace("颱風", "暴雨"));
    let file = dir.join("news/later");
    let mut list = Later::read(&file);
    for url in [UNKEPT, SPOKEN, UNSPOKEN] {
        list.save(url, "颱風", Timestamp::now()).expect("written");
    }
    let mut session = fixture_session(None);
    session.news.later = Some(file);
    session.kept = Copies::new(Some(kept));
    for sentence in SENTENCES {
        session.clips.insert(
            sentence.replace("颱風", "暴雨"),
            fixture_spoken(&[0.25; 240]),
        );
    }

    let app = headless_session_app(None, session);

    let saved: Vec<&Belongs> = app
        .world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .map(Job::belongs)
        .collect();
    assert_eq!(saved, [&Belongs::Saved(UNSPOKEN.to_owned())]);
    assert_eq!(app.world().resource::<ReadLater>().items().len(), 3);
}

/// A page saved for later, whose feed lists it too.
const PAGE: &str = "https://news.example/typhoon";
const TITLE: &str = "颱風來襲";

/// The news over one canned feed, with `PAGE` saved for later and kept,
/// its first sentence already spoken; answered with where its copy is.
fn saved_news(name: &str) -> (App, PathBuf) {
    let dir = temp_dir(name);
    let kept = Kept::at(dir.join("articles"));
    kept.keep_text(PAGE, TITLE, &SENTENCES.concat());
    let copy = kept.find(PAGE).expect("kept");
    (saved_news_in(&dir, &SENTENCES[..1]), copy)
}

/// The news over one canned feed, with `PAGE` saved for later, `spoken`
/// already spoken, and whatever copies `dir` keeps.
fn saved_news_in(dir: &Path, spoken: &[&str]) -> App {
    let file = dir.join("news/later");
    Later::read(&file)
        .save(PAGE, TITLE, Timestamp::now())
        .expect("written");
    let mut session = fixture_session(None);
    session.news = NewsReach::canned(&[(&default_feeds()[0].url, &feed(&[("股市大漲", 1)]))]);
    session.news.later = Some(file);
    session.kept = Copies::new(Some(Kept::at(dir.join("articles"))));
    for sentence in spoken {
        (session.clips).insert((*sentence).to_owned(), fixture_spoken(&[0.25; 240]));
    }
    let mut app = headless_session_app(None, session);
    opened(&mut app);
    app
}

/// Saved articles lead the news with how much of their voice is ready, and
/// give way to a source's own items when the list is narrowed to it.
#[test]
fn saved_articles_lead_the_news_and_give_way_under_a_filter() {
    let (mut app, _) = saved_news("later-rows");

    let frame = composed_frame(&app);
    assert!(frame.contains("★ 颱 風 來 襲"), "{frame}");
    assert!(frame.contains("◐ 50%"), "{frame}");
    press_key(&mut app, Key::Tab);
    settle(&mut app);

    assert!(!composed_frame(&app).contains('★'));
}

/// A saved article's row says its voice is ready once every sentence is.
#[test]
fn a_saved_article_reads_ready_once_wholly_spoken() {
    let (mut app, _) = saved_news("later-ready");

    app.world_mut()
        .resource_mut::<ClipCache>()
        .insert(SENTENCES[1].to_owned(), fixture_spoken(&[0.25; 240]));
    settle(&mut app);

    assert!(composed_frame(&app).contains('🔊'));
}

/// A sentence the voice gave up on does not hold the row below ready: its
/// job has nothing left to ask for it.
#[test]
fn a_saved_article_reads_ready_once_the_rest_is_given_up_on() {
    let (app, _) = saved_news("later-given-up");
    let mut app = voiced(app);

    for _ in 0..2 {
        assert!(!composed_frame(&app).contains('🔊'));
        speech_double(&app).asked().expect("a pass");
        speech_double(&app).spoke_badly(SENTENCES[1], "the device failed");
        settle(&mut app);
        // What the device said stands over the row.
        app.insert_resource(Toasts::default());
        settle(&mut app);
    }

    assert!(composed_frame(&app).contains('🔊'));
}

/// Enter on a saved article opens its copy and puts the news away.
#[test]
fn enter_on_a_saved_article_opens_its_copy() {
    let (mut app, _) = saved_news("later-open");

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(!is_open::<NewsRoot>(&mut app));
    assert_eq!(opened_title(&app), TITLE);
}

/// `x` on a saved article asks, then takes it off the list and its voice
/// off the jobs, leaving its copy.
#[test]
fn x_on_a_saved_article_asks_then_takes_it_off_keeping_its_copy() {
    let (mut app, copy) = saved_news("later-remove");

    press_key(&mut app, character('x'));
    confirm(&mut app);

    assert_eq!(app.world().resource::<ReadLater>().items(), []);
    assert!(app.world().resource::<Jobs>().rows().is_empty());
    assert!(copy.exists());
}

/// `x` on a feed's item takes nothing off, and says what can be.
#[test]
fn x_on_a_feeds_item_takes_nothing_off() {
    let (mut app, _) = saved_news("later-item");

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('x'));
    settle(&mut app);

    assert_eq!(
        said(&app),
        Some("這裡只能移除稍後讀的文章；新聞來源在設定的「來源」分頁")
    );
    assert_eq!(app.world().resource::<ReadLater>().items().len(), 1);
}

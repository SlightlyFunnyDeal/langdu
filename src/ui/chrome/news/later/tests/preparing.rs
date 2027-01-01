//! What saved articles are prepared with, and how many are unasked.

use bevy_app::App;
use bevy_ecs::prelude::ResMut;
use bevy_ecs::system::RunSystemOnce;
use bevy_input::keyboard::Key;
use jiff::Timestamp;

use crate::client::fixtures::fixture_spoken;
use crate::client::kept::Kept;
use crate::client::news::{Later, default_feeds};
use crate::client::settings::Setting;
use crate::common::text::as_book;
use crate::ui::app::Session;
use crate::ui::book::kept::Copies;
use crate::ui::chrome::news::NewsReach;
use crate::ui::chrome::news::later::{Preparing, ReadLater};
use crate::ui::chrome::news::tests::{feed, opened};
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::{Job, JobKind, JobStatus, Jobs};
use crate::ui::settings::Screen;
use crate::ui::test_harness::{
    answer_speech, change_setting, confirm, fixture_english, fixture_session, headless_session_app,
    run_command, said, settle, speech_double, temp_dir, voiced, without_translator,
};
use crate::ui::voice::cache::{ClipCache, TranslationCache};
use plurimus::testing::{character, composed_frame, press_key};

/// More than are worked at once unasked.
const SAVED: usize = 7;

const NONE: [usize; 0] = [];

/// The article saved `nth`, counting from the newest.
fn page(nth: usize) -> String {
    format!("https://news.example/{nth}")
}

/// Its one sentence, unlike any other's.
fn sentence(nth: usize) -> String {
    format!("第{}篇。", ["一", "二", "三", "四", "五", "六", "七"][nth])
}

/// A session with every article saved and kept, those `spoken` already so.
fn session(name: &str, spoken: impl IntoIterator<Item = usize>) -> Session {
    let dir = temp_dir(name);
    let kept = Kept::at(dir.join("articles"));
    let file = dir.join("news/later");
    let mut list = Later::read(&file);
    for nth in (0..SAVED).rev() {
        kept.keep_text(&page(nth), "文章", &sentence(nth));
        list.save(&page(nth), "文章", Timestamp::now())
            .expect("written");
    }
    let mut session = fixture_session(None);
    session.news = NewsReach::canned(&[(&default_feeds()[0].url, &feed(&[("股市大漲", 1)]))]);
    session.news.later = Some(file);
    session.kept = Copies::new(Some(kept));
    for nth in spoken {
        (session.clips).insert(sentence(nth), fixture_spoken(&[0.25; 240]));
    }
    session
}

fn started(session: Session) -> App {
    headless_session_app(None, session)
}

/// The same, with what is read aloud translated too.
fn started_translating(mut session: Session) -> App {
    (session.preferences)
        .change(&Setting::AutoTranslate(true))
        .expect("nothing is written without a file");
    started(session)
}

/// Which of the saved articles have a job of `kind`, newest first.
fn queued(app: &App, kind: JobKind) -> Vec<usize> {
    let jobs = app.world().resource::<Jobs>();
    let is_queued = |nth: &usize| jobs.saved(&page(*nth), kind).is_some();
    (0..SAVED).filter(is_queued).collect()
}

/// Puts the cursor of the news on the saved article `nth` and presses `l`.
fn press_l_on(app: &mut App, nth: usize) {
    opened(app);
    for _ in 0..nth {
        press_key(app, Key::ArrowDown);
    }
    press_key(app, character('l'));
    settle(app);
}

/// Another voice, which has spoken nothing.
fn voice_switched(app: &mut App) {
    (app.world_mut().resource_mut::<ClipCache>()).voice_as("another".to_owned());
    settle(app);
}

/// The newest five are voiced at start-up, and one that is ready already
/// takes no place among them.
#[test]
fn start_up_prepares_the_newest_five_that_are_short() {
    let app = started(session("preparing-start", [1]));

    assert_eq!(queued(&app, JobKind::Speak), [0, 2, 3, 4, 5]);
    assert_eq!(queued(&app, JobKind::Translate), NONE);
}

/// With no voice in its folder, one of the reader's own here that no download
/// lands in, there is nothing to prepare them with, and nothing is said to have
/// stopped.
#[test]
fn start_up_with_no_voice_prepares_nothing() {
    let mut session = session("preparing-voiceless", []);
    session.equipment.voice.is_present = false;
    session.equipment.voice.fetch = None;
    let mut app = started(session);
    speech_double(&app).failed("no such directory");
    settle(&mut app);

    assert_eq!(queued(&app, JobKind::Speak), NONE);
    let journal = app.world().resource::<Toasts>().journal();
    let is_named = journal.iter().any(|said| said.text.contains("文章"));
    assert!(!is_named, "{journal:?}");
}

/// A page of a browser prepares none of them, asked or not, and lists each
/// without saying how far it is.
#[test]
fn a_page_prepares_nothing() {
    let mut session = session("preparing-in-a-page", []);
    session.preferences.draw_on(Screen::Page);
    let mut app = started(session);

    press_l_on(&mut app, 6);

    assert_eq!(queued(&app, JobKind::Speak), NONE);
    let frame = composed_frame(&app);
    assert_eq!(frame.matches('★').count(), SAVED, "{frame}");
    assert!(!frame.contains('◐'), "{frame}");
}

/// With what is read aloud translated, the same five have their English too,
/// a ready one's as well: it is short of that.
#[test]
fn translating_prepares_the_english_of_the_newest_five() {
    let app = started_translating(session("preparing-english", [1]));

    assert_eq!(queued(&app, JobKind::Speak), [0, 2, 3, 4]);
    assert_eq!(queued(&app, JobKind::Translate), [0, 1, 2, 3, 4]);
}

/// Turned on in the middle, it queues nothing of the articles saved before.
#[test]
fn turning_it_on_queues_nothing_by_itself() {
    let mut app = started(session("preparing-turned-on", 0..SAVED));

    change_setting(&mut app, &Setting::AutoTranslate(true));

    assert_eq!(queued(&app, JobKind::Translate), NONE);
}

/// `l` on an article there was no room for prepares it all the same.
#[test]
fn l_prepares_an_article_past_the_five() {
    let mut app = started(session("preparing-asked", []));
    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4]);

    press_l_on(&mut app, 6);

    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4, 6]);
    assert_eq!(said(&app), Some("已重新排入朗讀：文章"));
}

/// `l` on one that has its voice and wants only English says which it is.
#[test]
fn l_on_a_spoken_article_queues_its_english() {
    let mut app = started(session("preparing-asked-english", 0..SAVED));
    change_setting(&mut app, &Setting::AutoTranslate(true));

    press_l_on(&mut app, 6);

    assert_eq!(queued(&app, JobKind::Speak), NONE);
    assert_eq!(queued(&app, JobKind::Translate), [6]);
    assert_eq!(said(&app), Some("已排入翻譯：文章"));
}

/// Another voice has spoken none of them, and takes up the newest five.
#[test]
fn a_voice_switch_queues_the_newest_five() {
    let mut app = started(session("preparing-switched", 0..SAVED));
    assert_eq!(queued(&app, JobKind::Speak), NONE);

    voice_switched(&mut app);

    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4]);
}

/// A finished job past the five is taken off when the voice changes, so that
/// `l` finds an article with none and queues it.
#[test]
fn a_finished_job_past_the_five_goes_and_l_queues_it() {
    let mut app = voiced(started(session("preparing-lapsed", 0..5)));
    assert_eq!(queued(&app, JobKind::Speak), [5, 6]);
    for _ in 0..2 {
        answer_speech(&mut app);
        settle(&mut app);
    }
    let done = |job: &Job| job.status() == JobStatus::Done;
    assert!(app.world().resource::<Jobs>().rows().iter().all(done));

    voice_switched(&mut app);
    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4]);

    press_l_on(&mut app, 6);
    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4, 6]);
}

/// English that goes is made again, as clips are.
#[test]
fn english_that_goes_is_queued_again() {
    let mut session = session("preparing-english-gone", 0..SAVED);
    for nth in 0..SAVED {
        let sentence = sentence(nth);
        let english = fixture_english(&sentence);
        session.translations.insert(sentence, english);
    }
    let mut app = started_translating(session);
    assert_eq!(queued(&app, JobKind::Translate), NONE);

    app.insert_resource(TranslationCache::default());
    settle(&mut app);

    assert_eq!(queued(&app, JobKind::Translate), [0, 1, 2, 3, 4]);
    assert_eq!(queued(&app, JobKind::Speak), NONE);
}

/// With nothing to translate with, an article is only voiced.
#[test]
fn with_no_translator_an_article_is_only_voiced() {
    let mut app = started(session("preparing-no-translator", 0..SAVED));
    change_setting(&mut app, &Setting::AutoTranslate(true));
    without_translator(&mut app);

    press_l_on(&mut app, 6);

    assert_eq!(queued(&app, JobKind::Translate), NONE);
    assert_eq!(said(&app), Some("已經存在稍後讀"));
}

/// An article taken off the list takes both its jobs with it.
#[test]
fn an_article_taken_off_takes_both_its_jobs() {
    let mut app = started_translating(session("preparing-removed", []));

    opened(&mut app);
    press_key(&mut app, character('x'));
    confirm(&mut app);

    assert_eq!(queued(&app, JobKind::Speak), [1, 2, 3, 4]);
    assert_eq!(queued(&app, JobKind::Translate), [1, 2, 3, 4]);
}

/// Clearing the whole cache is no way round the five: of seven articles that
/// had all been worked, the newest five are worked again.
#[test]
fn clearing_everything_puts_only_the_newest_five_back_to_work() {
    let mut app = voiced(started(session("preparing-cleared", [])));
    for nth in [5, 6] {
        press_l_on(&mut app, nth);
        press_key(&mut app, Key::Escape);
    }
    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4, 5, 6]);
    for _ in 0..SAVED {
        answer_speech(&mut app);
        settle(&mut app);
    }
    let done = |job: &Job| job.status() == JobStatus::Done;
    assert!(app.world().resource::<Jobs>().rows().iter().all(done));

    run_command(&mut app, "cache-clear all");
    confirm(&mut app);
    settle(&mut app);

    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4]);
}

/// With translating turned off, English that goes stays gone, and its
/// finished job goes with it rather than standing as done.
#[test]
fn english_that_goes_while_translating_is_off_is_left() {
    let mut app = voiced(started_translating(session("preparing-off", 0..SAVED)));
    for _ in 0..SAVED {
        answer_speech(&mut app);
        settle(&mut app);
    }
    assert_eq!(queued(&app, JobKind::Translate), [0, 1, 2, 3, 4]);

    change_setting(&mut app, &Setting::AutoTranslate(false));
    app.insert_resource(TranslationCache::default());
    settle(&mut app);

    assert_eq!(queued(&app, JobKind::Translate), NONE);
}

/// An article saved while translating is on has its English queued with its
/// voice.
#[test]
fn saving_an_article_queues_its_english_too() {
    let mut app = started_translating(session("preparing-saved", []));
    opened(&mut app);
    press_key(&mut app, character('x'));
    confirm(&mut app);
    assert_eq!(queued(&app, JobKind::Translate), [1, 2, 3, 4]);

    let book = as_book("文章".to_owned(), sentence(0));
    let save = move |mut later: ResMut<ReadLater>, mut preparing: Preparing| {
        (later.save(&page(0), &book, &mut preparing, Timestamp::now())).expect("written");
    };
    app.world_mut().run_system_once(save).expect("it runs");

    assert_eq!(queued(&app, JobKind::Speak), [0, 1, 2, 3, 4]);
    assert_eq!(queued(&app, JobKind::Translate), [0, 1, 2, 3, 4]);
}

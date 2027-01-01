//! The band under the page, driven through the reader's own keys.

mod again;

use bevy_app::App;
use bevy_ecs::change_detection::DetectChanges;
use bevy_input::keyboard::Key;

use crate::client::fetch::Fetchable;
use crate::ui::reading::page::Pages;

use super::{Pane, unasked, waiting};
use crate::ui::queue::jobs::{Job, JobKind, Jobs};
use crate::ui::settings::Screen;
use crate::ui::test_harness::{
    answer_speech, arriving, fixture_english, fixture_session, headless_app, headless_session_app,
    is_asking, page_index, press_burst, read_text, run_command, said, settle, speech_double,
    translate_text, voiced, without_translator, without_voice,
};
use crate::ui::voice::cache::TranslationCache;
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, composed_frame, press_key, press_key_with};

const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";
const FIRST: &str = "今天天氣很好。";

fn open_pane(app: &mut App) {
    press_key(app, character('e'));
    settle(app);
}

fn is_open(app: &App) -> bool {
    app.world().resource::<Pane>().is_open()
}

/// The point of the band: a reader looks down and sees what the
/// sentence they are on says.
#[test]
fn the_pane_shows_the_english_of_the_focused_sentence() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);
    answer_speech(&mut app);

    open_pane(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains(&fixture_english(FIRST)), "{frame}");
}

/// What lands while the jobs stand over the band is there once they close.
#[test]
fn an_answer_that_lands_under_the_jobs_is_shown_once_they_close() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);
    open_pane(&mut app);
    press_key(&mut app, character(','));
    press_key(&mut app, character(']'));

    answer_speech(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains(&fixture_english(FIRST)), "{frame}");
}

/// It follows the sentence in hand rather than a key of its own, so
/// moving on a sentence moves what it says.
#[test]
fn the_pane_follows_the_sentence_in_hand() {
    let mut app = voiced(headless_app());
    translate_text(&mut app, TWO_SENTENCES);
    answer_speech(&mut app);
    open_pane(&mut app);

    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains(&fixture_english("你好世界。")), "{frame}");
    assert!(!frame.contains(&fixture_english(FIRST)), "{frame}");
}

/// A pane that opened onto nothing and waited to be told a second time
/// would be a key that appears not to work.
#[test]
fn opening_the_pane_asks_for_the_chapter() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    assert!(app.world().resource::<Jobs>().rows().is_empty());

    open_pane(&mut app);

    let kinds: Vec<JobKind> = app
        .world()
        .resource::<Jobs>()
        .rows()
        .iter()
        .map(Job::kind)
        .collect();
    assert_eq!(kinds, [JobKind::Translate], "{kinds:?}");
}

/// Only opening asks. Following the focus into an untranslated chapter
/// is looking, not asking, which is what keeps translation something
/// the reader asked for.
#[test]
fn following_the_focus_asks_for_nothing() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    open_pane(&mut app);
    run_command(&mut app, "job-cancel");
    assert!(app.world().resource::<Jobs>().rows().is_empty());

    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    settle(&mut app);

    assert!(
        app.world().resource::<Jobs>().rows().is_empty(),
        "moving the focus queued a chapter nobody asked for"
    );
}

/// A sentence with no English yet says which it is waiting on, rather
/// than showing an empty band.
#[test]
fn a_sentence_with_no_english_says_what_it_is_waiting_for() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);

    open_pane(&mut app);

    assert!(composed_frame(&app).contains(&spaced(&waiting())));
}

/// And one whose chapter nobody asked about says so instead.
#[test]
fn a_chapter_nobody_asked_about_says_it_is_untranslated() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    open_pane(&mut app);
    run_command(&mut app, "job-cancel");
    settle(&mut app);

    assert!(composed_frame(&app).contains(&spaced(&unasked())));
}

/// The page is laid out over what the pane leaves, the way it is for
/// the sidebar and for a resize: fewer rows a page, so more pages.
#[test]
fn the_page_lays_itself_out_again_over_what_the_pane_leaves() {
    let mut app = voiced(headless_app());
    read_text(&mut app, &"今天天氣很好。".repeat(190));
    let before = page_count(&app);

    open_pane(&mut app);

    assert!(is_open(&app));
    assert!(
        page_count(&app) > before,
        "the page kept its rows: {before} pages either way"
    );
}

/// How many pages the text is laid out over.
fn page_count(app: &App) -> usize {
    app.world().resource::<Pages>().count()
}

#[test]
fn the_key_opens_the_pane_and_closes_it_again() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);

    open_pane(&mut app);
    assert!(is_open(&app));
    open_pane(&mut app);

    assert!(!is_open(&app), "a second press left it open");
}

/// The band open over `text`, whose first sentence has English four rows
/// long in a band that shows three.
fn over_long_english(text: &str) -> App {
    let mut app = voiced(headless_app());
    read_text(&mut app, text);
    let long = ["a rather long rendering"; 12].join(" ");
    app.world_mut()
        .resource_mut::<TranslationCache>()
        .insert(FIRST.to_owned(), long);
    open_pane(&mut app);
    app
}

/// A translation longer than the band scrolls by the paging keys, which
/// is what those keys mean while it overflows.
#[test]
fn a_long_translation_scrolls_by_the_paging_keys() {
    let mut app = over_long_english(TWO_SENTENCES);
    let before = composed_frame(&app);

    press_key(&mut app, Key::PageDown);
    settle(&mut app);

    assert_ne!(composed_frame(&app), before, "the pane did not scroll");
    assert_eq!(
        page_index(&app),
        0,
        "the page turned under a pane that was still scrolling"
    );
}

/// The last row in view is as far as it goes, with the band still full, and
/// the presses past it are not owed back.
#[test]
fn scrolling_past_the_end_stops_at_the_last_full_band() {
    let mut app = over_long_english(TWO_SENTENCES);

    for _ in 0..10 {
        press_key(&mut app, Key::PageDown);
        settle(&mut app);
    }
    let end = composed_frame(&app);
    let rows = end.lines().filter(|row| row.contains("rendering")).count();
    assert_eq!(rows, 3, "{end}");

    // Several in a frame are held to it as one is.
    press_burst(&mut app, [Key::PageDown, Key::PageDown, Key::PageUp]);
    settle(&mut app);

    assert_ne!(composed_frame(&app), end, "the press was swallowed");
}

/// English that fits has nothing to scroll, so the paging keys are the
/// page's, the band open or not.
#[test]
fn the_paging_keys_turn_the_page_under_a_band_with_nothing_to_scroll() {
    let mut app = voiced(headless_app());
    read_text(&mut app, &TWO_SENTENCES.repeat(60));
    open_pane(&mut app);

    press_key(&mut app, Key::PageDown);
    settle(&mut app);
    assert_eq!(page_index(&app), 1, "the band kept the key");

    press_key(&mut app, Key::PageUp);
    settle(&mut app);
    assert_eq!(page_index(&app), 0, "the band kept the key");
}

/// Which the page is laid out against is the pane being open, not what is
/// scrolled inside it: a paging key that marked the layout changed laid the
/// whole chapter out again, once per keystroke and once per autorepeat
/// frame while the key was held.
#[test]
fn scrolling_the_pane_does_not_lay_the_chapter_out_again() {
    let mut app = over_long_english(&FIRST.repeat(190));
    settle(&mut app);
    let laid = laid_out(&app);

    press_key(&mut app, Key::PageDown);
    settle(&mut app);

    assert_eq!(page_index(&app), 0, "it turned the page instead");
    assert_eq!(laid_out(&app), laid, "the chapter was laid out again");
}

/// And with the pane closed a paging key must not reach it at all.
#[test]
fn a_page_turn_with_the_pane_closed_leaves_the_layout_alone() {
    let mut app = voiced(headless_app());
    read_text(&mut app, &"今天天氣很好。".repeat(190));
    settle(&mut app);
    let laid = laid_out(&app);

    press_key(&mut app, Key::PageDown);
    settle(&mut app);

    assert_eq!(page_index(&app), 1, "the page did not turn");
    assert_eq!(laid_out(&app), laid, "turning a page laid the chapter out");
}

/// When the pages were last written, which is what everything drawn from
/// the layout is rebuilt by.
fn laid_out(app: &App) -> u32 {
    app.world().resource_ref::<Pages>().last_changed().get()
}

/// How the frame writes a run of wide glyphs, which is one space
/// between each.
fn spaced(said: &str) -> String {
    said.chars()
        .map(|glyph| glyph.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Opened over a sentence with no English and no translator to give it one,
/// the pane offers the translator, and then says how far it has got.
#[test]
fn with_no_translator_opening_the_pane_offers_one() {
    let mut app = voiced(headless_app());
    without_translator(&mut app);
    read_text(&mut app, TWO_SENTENCES);

    open_pane(&mut app);
    assert!(is_asking(&app));
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains(&spaced("尚未下載翻譯")), "{frame}");

    open_pane(&mut app);
    open_pane(&mut app);
    let double = arriving(&mut app, 42);
    assert_eq!(double.what, Fetchable::Translator);
    let frame = composed_frame(&app);
    assert!(frame.contains(&spaced("正在下載翻譯")), "{frame}");
    assert!(frame.contains("42%"), "{frame}");
    open_pane(&mut app);
    open_pane(&mut app);
    assert!(!is_asking(&app), "it was asked for again");
    assert!(!said(&app).is_some_and(|told| told.contains("已在下載")));
}

/// With neither, the translator is what the pane offers: a voice that would
/// not load leaves its thread translating.
#[test]
fn with_no_voice_either_the_translator_is_offered() {
    let mut app = headless_app();
    without_translator(&mut app);
    without_voice(&mut app);
    read_text(&mut app, TWO_SENTENCES);

    open_pane(&mut app);

    let double = arriving(&mut app, 3);
    assert_eq!(double.what, Fetchable::Translator);
}

/// A translator that is there and would not load is fetched again by the
/// command line, which checks it.
#[test]
fn with_a_translator_that_failed_the_band_says_how_to_fetch_it_again() {
    let mut app = voiced(headless_app());
    speech_double(&app).translator_lost("no such directory");
    settle(&mut app);
    read_text(&mut app, TWO_SENTENCES);

    open_pane(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("langdu fetch translator"), "{frame}");
    assert!(!frame.contains("翻 譯 中"), "{frame}");
}

/// English there already, a book's own or what was translated before, is
/// shown with no translator to make more.
#[test]
fn english_already_held_is_shown_with_no_translator() {
    let mut app = voiced(headless_app());
    without_translator(&mut app);
    read_text(&mut app, TWO_SENTENCES);
    app.world_mut()
        .resource_mut::<TranslationCache>()
        .insert(FIRST.to_owned(), "The weather is fine.".to_owned());

    open_pane(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("The weather is fine."), "{frame}");
    assert!(!is_asking(&app), "nothing is missing for this sentence");
}

/// A page of a browser has no translator to offer, and names what does, while
/// the English a saved book brought is shown there as anywhere.
#[test]
fn a_page_shows_the_english_there_is_and_names_the_app_for_the_rest() {
    let mut session = fixture_session(None);
    session.preferences.draw_on(Screen::Page);
    session.equipment.translator.fetch = None;
    let mut app = headless_session_app(None, session);
    without_translator(&mut app);
    (app.world_mut().resource_mut::<TranslationCache>())
        .insert(FIRST.to_owned(), "The weather is fine.".to_owned());
    read_text(&mut app, TWO_SENTENCES);

    open_pane(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains("The weather is fine."), "{frame}");

    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains(&spaced("安裝版可以翻譯")), "{frame}");
    assert!(!is_asking(&app));
}

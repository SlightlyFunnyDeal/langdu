//! The search: what it lists for what is typed, and where a row goes.

use bevy_app::App;
use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;

use super::{FindRoot, Finding, Hit, hits, matchable};
use crate::common::text::as_book;
use crate::ui::book::library::Library;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::overlay::Pick;
use crate::ui::test_harness::{
    answer_speech, chapter, column_of, double_click_at, drawn_at, fixture_book, focused_span,
    headless_book_app, holder, is_open, press_burst, settle, touch_on, voiced,
};
use crate::ui::voice::playback::Player;
use crate::ui::voice::transport::Transport;
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, click, composed_frame, press_key, press_key_with, send_paste};

const FIRST: &str = "今天天氣很好。我們讀書。";
const SECOND: &str = "你好世界。今天我們去公園走走。";

/// The reader over a book of two chapters, with the search open.
fn finding() -> App {
    let mut app = headless_book_app(Some(fixture_book(&[FIRST, SECOND])));
    press_key_with(
        &mut app,
        character('f'),
        KeyModifiers::none().with_ctrl(true),
    );
    settle(&mut app);
    app
}

/// Types `line` in place of what the field holds, as an input method does.
fn look_for(app: &mut App, line: &str) {
    press_key_with(app, character('a'), KeyModifiers::none().with_ctrl(true));
    send_paste(app, line);
    settle(app);
}

/// The sentences listed, each with its chapter.
fn listed(app: &mut App) -> Vec<(usize, &str)> {
    let mut findings = app.world_mut().query::<&Finding>();
    let finding = findings.single(app.world()).expect("the search is open");
    let opened = app.world().resource::<Opened>();
    let sentence = |hit: &Hit| {
        let text = opened.chapter_text(hit.chapter).expect("a chapter");
        &text[hit.sentence.clone()]
    };
    (finding.hits.iter())
        .map(|hit| (hit.chapter, sentence(hit)))
        .collect()
}

/// The row in hand.
fn picked(app: &mut App) -> usize {
    let mut lists = app.world_mut().query_filtered::<&Pick, With<Finding>>();
    let pick = lists.single(app.world()).expect("the search is open");
    pick.at()
}

/// What `line` is found in, in a text of one chapter.
fn found_in<'t>(text: &'t str, line: &str) -> Vec<(&'t str, &'t str)> {
    let opened = Opened::opened_at(as_book(String::new(), text.to_owned()), 0);
    hits(&[matchable(text)], &opened, line)
        .into_iter()
        .map(|hit| (&text[hit.sentence], &text[hit.at]))
        .collect()
}

#[test]
fn a_line_lists_its_sentences_through_the_book_in_order() {
    let mut app = finding();
    assert_eq!(holder(&mut app), Holder::Find);

    look_for(&mut app, "我們");

    let expected = [(0, "我們讀書。"), (1, "今天我們去公園走走。")];
    assert_eq!(listed(&mut app), expected);
}

/// 蒙 folds to a character of four bytes, so a match after one is placed by
/// its characters.
#[test]
fn a_match_is_placed_past_a_character_whose_fold_is_another_length() {
    let (text, wanted) = ("蒙古人今天來。", "今天");
    assert_ne!(
        matchable(text).len(),
        text.len(),
        "the fixture folds evenly"
    );

    assert_eq!(found_in(text, wanted), [(text, wanted)]);
}

#[test]
fn a_line_in_the_other_script_or_case_is_found() {
    assert_eq!(found_in("我們讀書。", "读书"), [("我們讀書。", "讀書")]);
    assert_eq!(found_in("我们读书。", "讀書"), [("我们读书。", "读书")]);
    assert_eq!(found_in("他用AI。", " ai "), [("他用AI。", "AI")]);
}

#[test]
fn a_sentence_that_holds_it_twice_is_one_row() {
    assert_eq!(
        found_in("天天今天。明天。", "天"),
        [("天天今天。", "天"), ("明天。", "天")]
    );
}

/// A focus rests on no punctuation, so there would be nowhere to go.
#[test]
fn a_line_with_no_word_finds_nothing() {
    for line in ["", "  ", "。", "，。"] {
        assert_eq!(found_in("好，好。", line), [], "{line:?}");
    }
}

/// The book is not said to lack what was not looked for.
#[test]
fn only_a_line_with_a_word_is_said_to_be_missing() {
    let mut app = finding();
    look_for(&mut app, "，");
    assert!(
        !composed_frame(&app).contains("沒"),
        "{}",
        composed_frame(&app)
    );

    look_for(&mut app, "沒有這個");
    drawn_at(&app, "書中沒有這段文字");
}

/// A line may run from one sentence into the next, and is drawn no further
/// than the one it starts in.
#[test]
fn a_line_across_two_sentences_is_listed_under_the_first() {
    let mut app = finding();

    look_for(&mut app, "好。我們");

    assert_eq!(listed(&mut app), [(0, "今天天氣很好。")]);
    drawn_at(&app, "今天天氣很好。");
}

#[test]
fn enter_goes_to_the_match_in_another_chapter() {
    let mut app = finding();
    look_for(&mut app, "公園");

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(!is_open::<FindRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Reader);
    assert_eq!(chapter(&app), 1);
    let start = SECOND.find("公園").expect("the fixture holds it");
    assert_eq!(focused_span(&app).map(|span| span.start), Some(start));
}

/// A line and its Enter between two ticks go to what was typed, not to what
/// was listed before it.
#[test]
fn a_line_sent_with_its_enter_goes_to_what_it_names() {
    let mut app = finding();
    look_for(&mut app, "天氣");

    press_burst(
        &mut app,
        [Key::Backspace, Key::Backspace]
            .into_iter()
            .chain("世界".chars().map(character))
            .chain([Key::Enter]),
    );
    settle(&mut app);

    assert!(!is_open::<FindRoot>(&mut app));
    assert_eq!(chapter(&app), 1);
}

#[test]
fn enter_with_nothing_listed_leaves_the_search_open() {
    let mut app = finding();
    look_for(&mut app, "沒有這個");

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(is_open::<FindRoot>(&mut app));
    press_key(&mut app, Key::Escape);
    assert!(!is_open::<FindRoot>(&mut app));
}

/// A click picks its row and a second goes to it; a finger's first goes.
#[test]
fn a_second_click_goes_or_a_fingers_first() {
    let mut app = finding();
    look_for(&mut app, "我們");
    let (x, y) = drawn_at(&app, "公園走走");

    click(&mut app, x, y);
    settle(&mut app);
    assert!(is_open::<FindRoot>(&mut app));
    assert_eq!(picked(&mut app), 1);
    double_click_at(&mut app, x, y);
    settle(&mut app);
    assert!(!is_open::<FindRoot>(&mut app));
    assert_eq!(chapter(&app), 1);

    let mut app = finding();
    touch_on(&mut app);
    look_for(&mut app, "我們");
    let (x, y) = drawn_at(&app, "公園走走");
    click(&mut app, x, y);
    settle(&mut app);
    assert!(!is_open::<FindRoot>(&mut app));
}

/// Another book opened under the search is searched in its place, so no row
/// names a place in a text that has gone.
#[test]
fn a_book_replaced_under_the_search_is_searched_anew() {
    let mut app = finding();
    look_for(&mut app, "我們");

    app.world_mut()
        .run_system_cached(|mut library: Library| {
            library.open_book(as_book(String::new(), "我們走。".to_owned()), None);
        })
        .expect("the library");
    settle(&mut app);
    settle(&mut app);

    assert_eq!(listed(&mut app), [(0, "我們走。")]);
    drawn_at(&app, "我們走。");
}

/// A long sentence is cut either side of the match, never through it, and
/// each row ends on its chapter's title.
#[test]
fn a_row_shows_the_match_and_its_chapter() {
    let long = format!("{}公園{}。", "很".repeat(60), "好".repeat(60));
    let mut app = headless_book_app(Some(fixture_book(&["今天。", &long])));
    press_key_with(
        &mut app,
        character('f'),
        KeyModifiers::none().with_ctrl(true),
    );
    look_for(&mut app, "公園");

    let (_, y) = drawn_at(&app, "很公園好");
    let title = app
        .world()
        .resource::<Opened>()
        .chapter_title(1)
        .into_owned();
    assert!(column_of(&app, y, "…很").is_some(), "no cut at the start");
    assert!(column_of(&app, y, "好…").is_some(), "no cut at the end");
    assert!(column_of(&app, y, &title).is_some(), "no {title}");
}

/// The focused word's other sentences are what the search opens on, the pick
/// past the one being read.
#[test]
fn it_opens_on_the_sentences_of_the_word_in_focus() {
    let mut app = finding();

    let expected = [(0, "今天天氣很好。"), (1, "今天我們去公園走走。")];
    assert_eq!(listed(&mut app), expected);
    assert_eq!(picked(&mut app), 1);

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert_eq!(chapter(&app), 1);
    let start = SECOND.find("今天").expect("the fixture holds it");
    assert_eq!(focused_span(&app).map(|span| span.start), Some(start));

    // Nothing follows the last, so the pick goes round to the first.
    press_key_with(
        &mut app,
        character('f'),
        KeyModifiers::none().with_ctrl(true),
    );
    settle(&mut app);
    assert_eq!(picked(&mut app), 0);
}

#[test]
fn typing_takes_the_place_of_the_word_it_opened_on() {
    let mut app = finding();

    send_paste(&mut app, "世界");
    settle(&mut app);

    assert_eq!(listed(&mut app), [(1, "你好世界。")]);
}

/// A chapter can hold no word to focus, as a cover that is only a picture.
#[test]
fn with_no_word_in_focus_it_opens_empty() {
    let mut app = headless_book_app(Some(fixture_book(&["。", FIRST])));
    press_key_with(
        &mut app,
        character('f'),
        KeyModifiers::none().with_ctrl(true),
    );
    settle(&mut app);

    assert!(is_open::<FindRoot>(&mut app));
    assert_eq!(listed(&mut app), []);
}

/// While a voice reads, the reader is where it has got to, not where the
/// focus was left.
#[test]
fn the_pick_starts_past_the_sentence_being_read() {
    let text = "今天天氣很好。今天讀書。今天走路。";
    let mut app = voiced(headless_book_app(Some(fixture_book(&[text]))));
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);
    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    assert_eq!(app.world().resource::<Transport>().reading_from(), Some(1));

    press_key_with(
        &mut app,
        character('f'),
        KeyModifiers::none().with_ctrl(true),
    );
    settle(&mut app);

    assert_eq!(picked(&mut app), 2);
}

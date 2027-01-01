use crate::reader::{Block, BlockKind, Book, Chapter};
use bevy_input::keyboard::Key;

use crate::ui::reading::page::{Pages, View};
use crate::ui::test_harness::{
    chapter, fixture_book, focused, focused_span, headless_app, headless_book_app, hold_key,
    page_index, read_text, run_command, said, settle,
};
use plurimus::testing::{character, press_key};

/// Two lines of four words each on a 40-cell page.
const VERSE: &str = "今天天氣很好\n你好世界";

/// The spans tile the text, so what a focus may rest on is a subset of
/// them, the punctuation left out: an arrow never lands on "。".
#[test]
fn only_the_words_holding_something_readable_rest_a_focus() {
    let mut app = headless_app();
    read_text(&mut app, "今天好。");
    let reading = crate::ui::test_harness::reading(&app);

    let rested: Vec<&str> = reading
        .focusable()
        .iter()
        .map(|span| reading.word(span))
        .collect();
    assert_eq!(rested, ["今天", "好"]);
}

#[test]
fn a_new_text_puts_the_focus_on_its_first_word() {
    let mut app = headless_app();
    read_text(&mut app, VERSE);

    assert_eq!(focused(&app), Some("今天"));
}

#[test]
fn right_advances_and_left_goes_back_in_lines() {
    let mut app = headless_app();
    read_text(&mut app, VERSE);

    press_key(&mut app, Key::ArrowRight);
    assert_eq!(focused(&app), Some("天氣"));
    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(focused(&app), Some("今天"));
}

/// Held, an arrow keeps moving: a word for the press and one for each
/// repeat after it.
#[test]
fn a_held_arrow_moves_a_word_for_every_repeat() {
    let mut app = headless_app();
    read_text(&mut app, VERSE);

    hold_key(&mut app, Key::ArrowRight, 2);

    assert_eq!(focused(&app), Some("好"));
}

#[test]
fn down_crosses_to_the_next_line() {
    let mut app = headless_app();
    read_text(&mut app, VERSE);

    press_key(&mut app, Key::ArrowDown);
    assert_eq!(focused(&app), Some("你好"));
}

#[test]
fn the_arrows_turn_with_the_page() {
    let mut app = headless_app();
    read_text(&mut app, VERSE);
    press_key(&mut app, character('v'));

    // Crossing lands beside where the eye already was, so from two
    // rows down the first column that is 世界, not the column's first
    // word.
    press_key(&mut app, Key::ArrowDown);
    assert_eq!(focused(&app), Some("天氣"));
    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(focused(&app), Some("世界"));
}

/// A heading over a line of text, the blank line between them, and
/// enough text after to fill a second page that a crossing which
/// missed the line could fall onto instead.
fn app_under_a_heading() -> bevy_app::App {
    let text = format!("第一章\n今天天氣很好。{}", "你好世界。".repeat(200));
    let mut chapter = Chapter::from_text(text);
    chapter.blocks[0].kind = BlockKind::Heading(1);
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter],
        ..Book::default()
    }));
    settle(&mut app);
    app
}

#[test]
fn crossing_passes_the_blank_line_under_a_heading() {
    let mut app = app_under_a_heading();
    assert_eq!(focused(&app), Some("第"));

    press_key(&mut app, Key::ArrowDown);
    assert_eq!(focused(&app), Some("今天"));
    press_key(&mut app, Key::ArrowUp);
    assert_eq!(focused(&app), Some("第"));
}

#[test]
fn crossing_passes_the_blank_column_beside_a_heading() {
    let mut app = app_under_a_heading();
    press_key(&mut app, character('v'));

    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(focused(&app), Some("今天"));
}

/// A scene break stands on a line of its own with no word on it.
#[test]
fn crossing_passes_a_line_holding_only_a_mark() {
    let mut chapter = Chapter::from_text("今天天氣很好。\n你好世界。".to_owned());
    chapter.blocks.insert(
        1,
        Block {
            kind: BlockKind::Rule,
            span: 21..21,
        },
    );
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter],
        ..Book::default()
    }));
    settle(&mut app);

    press_key(&mut app, Key::ArrowDown);
    assert_eq!(focused(&app), Some("你好"));
}

/// Two chapters of one line each, so either chapter's first line is
/// also its last.
fn two_chapters() -> bevy_app::App {
    headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好世界。"])))
}

/// Off a chapter's end an arrow goes on into the next, at its first word,
/// whether it runs along the line or across it.
#[test]
fn an_arrow_off_a_chapters_end_opens_the_next() {
    for on in [Key::ArrowDown, Key::ArrowRight] {
        let mut app = two_chapters();
        press_key(&mut app, Key::End);
        assert_eq!(focused(&app), Some("好"), "{on:?}");

        press_key(&mut app, on.clone());

        assert_eq!(chapter(&app), 1, "{on:?}");
        assert_eq!(focused(&app), Some("你好"), "{on:?}");
    }
}

/// Back off a chapter's start, an arrow lands on the last word of the
/// chapter before, as a page turned back does.
#[test]
fn an_arrow_off_a_chapters_start_opens_the_one_before_at_its_end() {
    for back in [Key::ArrowUp, Key::ArrowLeft] {
        let mut app = two_chapters();
        press_key(&mut app, character(']'));
        assert_eq!(focused(&app), Some("你好"), "{back:?}");

        press_key(&mut app, back.clone());

        assert_eq!(chapter(&app), 0, "{back:?}");
        assert_eq!(focused(&app), Some("好"), "{back:?}");
    }
}

/// The book's own ends stop an arrow without a word: a pasted text is a
/// book of one chapter, and has no chapter to be told it is the last of.
#[test]
fn an_arrow_off_the_books_ends_stops_silently() {
    let mut app = two_chapters();
    let before = said(&app).map(str::to_owned);
    for back in [Key::ArrowUp, Key::ArrowLeft] {
        press_key(&mut app, back.clone());
        assert_eq!(
            (chapter(&app), focused(&app)),
            (0, Some("今天")),
            "{back:?}"
        );
    }

    press_key(&mut app, character(']'));
    press_key(&mut app, Key::End);
    for on in [Key::ArrowDown, Key::ArrowRight] {
        press_key(&mut app, on.clone());
        assert_eq!((chapter(&app), focused(&app)), (1, Some("世界")), "{on:?}");
    }
    assert_eq!(said(&app).map(str::to_owned), before);
}

#[test]
fn the_focus_stops_at_either_end() {
    let mut app = headless_app();
    read_text(&mut app, "你好");

    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(focused(&app), Some("你好"));
    press_key(&mut app, Key::ArrowRight);
    assert_eq!(focused(&app), Some("你好"));
}

#[test]
fn every_word_is_reachable_by_advancing() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。你好，世界。");
    let words = reading_words(&app);

    let mut seen = vec![focused(&app).expect("a focus").to_owned()];
    for _ in 1..words {
        press_key(&mut app, Key::ArrowRight);
        seen.push(focused(&app).expect("a focus").to_owned());
    }

    assert_eq!(seen.len(), words);
    assert_eq!(seen[words - 1], "世界");
}

fn reading_words(app: &bevy_app::App) -> usize {
    crate::ui::test_harness::reading(app).focusable().len()
}

#[test]
fn a_direction_there_is_none_of_moves_nothing_and_says_so() {
    let mut app = headless_app();
    read_text(&mut app, VERSE);

    run_command(&mut app, "focus-move sideways");

    assert_eq!(said(&app), Some("無此方向：sideways"));
    assert_eq!(focused(&app), Some("今天"));
}

/// A page turned away from the focus, as a voice reading on turns it, is
/// where an arrow across the lines goes on from: its own first line, not
/// the page after it.
#[test]
fn an_arrow_on_a_page_turned_from_the_focus_goes_to_its_first_line() {
    let mut app = headless_app();
    read_text(
        &mut app,
        &"今天天氣很好。你好世界。我們去公園走走。".repeat(200),
    );
    assert!(
        app.world().resource::<Pages>().count() > 2,
        "the fixture is short"
    );
    app.world_mut().resource_mut::<View>().turn_to(1);
    settle(&mut app);

    press_key(&mut app, Key::ArrowDown);

    let first = app
        .world()
        .resource::<Pages>()
        .get(1)
        .and_then(|page| page.units.first());
    let first = first.map(|unit| unit.span.start);
    assert_eq!(page_index(&app), 1, "the page on screen was passed over");
    assert_eq!(focused_span(&app).map(|span| span.start), first);
}

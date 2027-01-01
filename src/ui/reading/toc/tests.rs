//! The list of places: opening it, choosing from it, and what it leaves the page.

use crate::reader::{Book, Chapter, TocEntry};
use bevy_app::App;
use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;
use bevy_input_focus::InputFocus;
use plurimus::ratatui_core::layout::Rect;
use plurimus::widget::UiArea;

use plurimus::ui::style::UiLabel;

use super::*;
use crate::ui::chrome::layout::CURSOR;
use crate::ui::reading::page::Pages;
use crate::ui::test_harness::{
    double_click_at, focused, focused_span, headless_book_app, line_with, reading, run_command,
    settle, voiced,
};
use crate::ui::text::ELLIPSIS;
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, click, composed_frame, press_key, press_key_with, scroll_at};

mod language;
mod resize;

fn chaptered(titles: &[&str], text: &str) -> Book {
    Book {
        title: "傾城之戀".to_owned(),
        chapters: titles
            .iter()
            .map(|title| {
                let mut chapter = Chapter::from_text(text.to_owned());
                chapter.title = Some((*title).to_owned());
                chapter
            })
            .collect(),
        contents: titles
            .iter()
            .enumerate()
            .map(|(at, title)| TocEntry {
                label: (*title).to_owned(),
                depth: usize::from(at > 0),
                chapter: at,
                offset: 0,
            })
            .collect(),
        ..Book::default()
    }
}

#[test]
fn t_opens_the_list_of_places_and_closes_it_again() {
    let mut app = headless_book_app(Some(chaptered(&["第一章", "第二章"], "今天天氣很好。")));

    press_key(&mut app, character('t'));
    settle(&mut app);
    assert!(
        composed_frame(&app).contains("第 二 章"),
        "{}",
        composed_frame(&app)
    );

    press_key(&mut app, character('t'));
    settle(&mut app);
    assert!(!composed_frame(&app).contains("第 二 章"));
}

/// The page narrows to what is left and lays itself out again, the
/// way it does for a resize, so the list is beside the text rather
/// than over it - and a narrower page holds less.
#[test]
fn the_page_narrows_and_repaginates_while_it_is_open() {
    let mut app = headless_book_app(Some(chaptered(
        &["第一章"],
        &"今天天氣很好。你好世界。".repeat(110),
    )));
    settle(&mut app);
    let whole = app.world().resource::<Pages>().count();

    press_key(&mut app, character('t'));
    settle(&mut app);

    assert!(
        app.world().resource::<Pages>().count() > whole,
        "a narrower page held as much: {whole} pages either way"
    );
}

/// Enter goes where the row points and puts the list away, which is
/// what a table of contents is for.
#[test]
fn choosing_a_place_opens_its_chapter_and_closes_the_list() {
    let mut app = headless_book_app(Some(Book {
        chapters: vec![
            Chapter::from_text("今天天氣很好。".to_owned()),
            Chapter::from_text("你好世界。".to_owned()),
        ],
        contents: vec![
            TocEntry {
                label: "第一章".to_owned(),
                depth: 0,
                chapter: 0,
                offset: 0,
            },
            TocEntry {
                label: "第二章".to_owned(),
                depth: 0,
                chapter: 1,
                offset: 0,
            },
        ],
        ..Book::default()
    }));

    press_key(&mut app, character('t'));
    settle(&mut app);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert_eq!(reading(&app).document().text(), "你好世界。");
    assert!(!composed_frame(&app).contains("第 二 章"));
    assert_eq!(focused(&app), Some("你好"));
}

const THREE_SENTENCES: &str = "今天天氣很好。你好世界。我們去公園走走。";

/// Where `said` starts in [`THREE_SENTENCES`].
fn byte_of(said: &str) -> usize {
    THREE_SENTENCES.find(said).expect("a byte to point at")
}

/// A chapter with two places: its top, and the byte at `into`.
fn two_places(into: usize) -> Book {
    Book {
        chapters: vec![Chapter::from_text(THREE_SENTENCES.to_owned())],
        contents: vec![
            TocEntry {
                label: "開頭".to_owned(),
                depth: 0,
                chapter: 0,
                offset: 0,
            },
            TocEntry {
                label: "後段".to_owned(),
                depth: 0,
                chapter: 0,
                offset: into,
            },
        ],
        ..Book::default()
    }
}

/// The row the list opens on, put away again.
fn rests_on(app: &mut App) -> String {
    press_key(app, character('t'));
    settle(app);
    let frame = composed_frame(app);
    press_key(app, character('t'));
    settle(app);
    line_with(&frame, CURSOR).to_owned()
}

/// Opens the list at its first place and goes to the one after.
fn choose_second(app: &mut App) {
    press_key(app, character('t'));
    settle(app);
    press_key(app, Key::ArrowDown);
    press_key(app, Key::Enter);
    settle(app);
}

/// An entry that points into the middle of a chapter lands there,
/// which is what the mid-file entries `epub` resolves are for.
#[test]
fn an_entry_pointing_into_a_chapter_lands_where_it_points() {
    let into = byte_of("我們");
    let mut app = headless_book_app(Some(two_places(into)));
    settle(&mut app);

    choose_second(&mut app);

    assert_eq!(
        focused_span(&app).map(|span| span.start),
        Some(into),
        "it landed at the top instead"
    );
}

/// The list opens on the place the focus is in, not the chapter's last: at
/// the second once the focus reaches it, even where it points past the start
/// of the word landed on.
#[test]
fn the_list_rests_on_the_place_the_focus_is_in() {
    for (into, landed) in [(byte_of("我們"), "我"), (byte_of("好世"), "你好")] {
        let mut app = headless_book_app(Some(two_places(into)));
        settle(&mut app);
        assert!(rests_on(&mut app).contains("開 頭"));

        choose_second(&mut app);
        assert_eq!(focused(&app), Some(landed));
        assert!(rests_on(&mut app).contains("後 段"));
    }
}

/// While the voice reads, the page follows it and the focus stays behind, so
/// the list opens on the place being read.
#[test]
fn the_list_rests_on_the_place_the_voice_is_reading() {
    let mut app = voiced(headless_book_app(Some(two_places(byte_of("我們")))));
    settle(&mut app);
    press_key(&mut app, character(' '));
    assert!(rests_on(&mut app).contains("開 頭"));

    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );

    assert_eq!(focused_span(&app).map(|span| span.start), Some(0));
    assert!(rests_on(&mut app).contains("後 段"));
}

/// The list is laid out beside the page, so what moves the page moves
/// it too rather than leaving it standing over the text.
#[test]
fn the_list_moves_to_the_other_side_when_the_text_turns() {
    let mut app = headless_book_app(Some(chaptered(&["第一章", "第二章"], "今天天氣很好。")));
    settle(&mut app);
    press_key(&mut app, character('t'));
    settle(&mut app);
    let docked_right = listed_at(&mut app);

    run_command(&mut app, "orientation-toggle");
    settle(&mut app);

    let docked_left = listed_at(&mut app);
    assert_eq!(docked_right, Rect::new(64, 2, 14, 19));
    assert_eq!(docked_left, Rect::new(2, 2, 14, 19));
}

/// Where the list is placed, as the app placed it.
fn listed_at(app: &mut bevy_app::App) -> Rect {
    let mut lists = app
        .world_mut()
        .query_filtered::<&UiArea, With<ContentsList>>();
    match lists.single(app.world()).expect("the list is spawned") {
        UiArea::Fixed(rect) => *rect,
        UiArea::Fill => panic!("the list fills the screen"),
    }
}

/// A book that carries no table of contents is still navigable, its
/// chapters being places a reader can be told about.
#[test]
fn a_book_with_no_contents_lists_its_chapters() {
    let mut opened = chaptered(&["第一章", "第二章"], "今天天氣很好。");
    opened.contents.clear();
    let mut app = headless_book_app(Some(opened));

    press_key(&mut app, character('t'));
    settle(&mut app);

    assert!(
        composed_frame(&app).contains("第 二 章"),
        "{}",
        composed_frame(&app)
    );
}

/// While it is open its arrows move its own selection, the way the
/// paste box's cursor keys are the editor's.
#[test]
fn its_arrows_move_the_list_rather_than_the_reader() {
    let mut app = headless_book_app(Some(chaptered(&["第一章", "第二章"], "今天天氣很好。")));
    settle(&mut app);
    let resting = focused(&app).map(str::to_owned);

    press_key(&mut app, character('t'));
    settle(&mut app);
    press_key(&mut app, Key::ArrowDown);

    assert_eq!(focused(&app).map(str::to_owned), resting);
}

#[test]
fn escape_closes_it_and_leaves_the_reading_where_it_was() {
    let mut app = headless_book_app(Some(chaptered(&["第一章", "第二章"], "今天天氣很好。")));

    press_key(&mut app, character('t'));
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!composed_frame(&app).contains("第 二 章"));
    assert_eq!(reading(&app).document().text(), "今天天氣很好。");
}

#[test]
fn a_reader_with_no_book_is_told_rather_than_shown_an_empty_list() {
    let mut app = crate::ui::test_harness::headless_app();

    run_command(&mut app, "contents-toggle");

    assert_eq!(crate::ui::test_harness::said(&app), Some("尚無文字"));
}

/// A book of one chapter and no contents has nowhere to go, which the
/// list says rather than offering its one chapter as a place.
#[test]
fn a_book_of_one_chapter_and_no_contents_says_so() {
    let mut alone = chaptered(&["第一章"], "今天天氣很好。");
    alone.contents.clear();
    let mut app = headless_book_app(Some(alone));

    press_key(&mut app, character('t'));
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("沒 有 目 錄"), "{frame}");
    assert!(!frame.contains("› 第 一 章"), "{frame}");
}

/// The box fits its longest label within its bounds, and a label is cut
/// with its indent counted, so a nested row fits the box it is in.
#[test]
fn nested_rows_are_cut_to_the_box_with_their_indent() {
    let long = "很長很長的章節名稱，長到一行放不下";
    let mut book = chaptered(&["第一章", "第二章", "第三章"], "今天天氣很好。");
    for (depth, entry) in book.contents.iter_mut().enumerate() {
        entry.depth = depth * 2;
        entry.label = long.to_owned();
    }
    let mut app = headless_book_app(Some(book));

    press_key(&mut app, character('t'));
    settle(&mut app);

    let room = listed_at(&mut app).width - 2;
    assert_eq!(room + 4, 32, "the box did not widen to its widest");
    let world = app.world_mut();
    let mut labels = world.query_filtered::<&UiLabel, With<ContentsRow>>();
    for label in labels.iter(world) {
        assert!(
            u16::try_from(label.0.width()).unwrap_or(u16::MAX) <= room,
            "{:?} is wider than {room}",
            label.0
        );
        let said = label.0.to_string();
        assert!(said.ends_with(ELLIPSIS), "{said} was cut unsaid");
    }
}

/// A list longer than its box scrolls under the wheel without moving its
/// cursor, and a click then lands on the row drawn under it, a second
/// click opening it.
#[test]
fn a_scrolled_list_is_clicked_where_it_is_drawn() {
    let titles: Vec<String> = (0..30).map(|at| format!("篇{at:02}")).collect();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let mut app = headless_book_app(Some(chaptered(&titles, "今天天氣很好。")));
    press_key(&mut app, character('t'));
    settle(&mut app);
    let list = listed_at(&mut app);
    let opened = composed_frame(&app);
    let top = opened.lines().nth(usize::from(list.y)).unwrap_or_default();
    assert!(top.contains("篇 00"), "it opened scrolled: {opened}");
    for _ in 0..5 {
        scroll_at(&mut app, list.x + 2, list.y + 1, 1);
    }
    settle(&mut app);
    let frame = composed_frame(&app);
    let row = |y: u16| frame.lines().nth(usize::from(y)).unwrap_or_default();
    assert!(
        !row(list.y).contains("篇 00"),
        "the list did not scroll: {frame}"
    );
    let drawn: usize = row(list.y + 1)
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .expect("a chapter is drawn there");

    click(&mut app, list.x + 4, list.y + 1);
    click(&mut app, list.x + 4, list.y + 1);

    assert_eq!(app.world().resource::<Opened>().index(), drawn, "{frame}");
}

/// A double click opens a row of a list the reader took the keyboard from
/// by a click on the page.
#[test]
fn a_double_click_opens_a_row_of_a_list_that_lost_the_keyboard() {
    let mut app = headless_book_app(Some(chaptered(&["第一章", "第二章"], "今天天氣很好。")));
    press_key(&mut app, character('t'));
    settle(&mut app);
    let page = crate::ui::test_harness::placed_at(&app, crate::ui::chrome::layout::Slot::Page);
    click(&mut app, page.x, page.y);
    let focused = app.world().resource::<InputFocus>().get();
    assert!(
        focused.is_none_or(|focused| app.world().get::<ContentsList>(focused).is_none()),
        "the page did not take the keyboard"
    );
    let list = listed_at(&mut app);

    double_click_at(&mut app, list.x + 4, list.y + 1);

    assert_eq!(app.world().resource::<Opened>().index(), 1);
}

/// For a finger the first tap on a chapter goes there: a tap is never
/// timed into a double one.
#[test]
fn for_a_finger_one_tap_on_a_chapter_goes_there() {
    let mut app = headless_book_app(Some(chaptered(&["第一章", "第二章"], "今天天氣很好。")));
    crate::ui::test_harness::touch_on(&mut app);
    press_key(&mut app, character('t'));
    settle(&mut app);
    let list = listed_at(&mut app);

    click(&mut app, list.x + 4, list.y + 1);
    settle(&mut app);

    assert_eq!(app.world().resource::<Opened>().index(), 1);
}

/// A button standing for a key a widget answers for itself presses that
/// key into the widget: the contents' go button opens the chapter under
/// its cursor, as Enter does.
#[test]
fn for_a_finger_the_go_button_presses_enter_into_the_list() {
    use crate::ui::chrome::hints::Press;
    use crate::ui::chrome::hints::bar::HintTargets;

    let mut app = headless_book_app(Some(chaptered(&["第一章", "第二章"], "今天天氣很好。")));
    crate::ui::test_harness::touch_on(&mut app);
    press_key(&mut app, character('t'));
    settle(&mut app);
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    let go = app
        .world()
        .resource::<HintTargets>()
        .0
        .iter()
        .find(|(_, press)| *press == Press::Key(crate::common::keys::Key::Enter))
        .map(|(rect, _)| *rect)
        .expect("a go button on the contents' row");

    click(&mut app, go.x + 1, go.y + 1);
    settle(&mut app);
    settle(&mut app);

    assert_eq!(app.world().resource::<Opened>().index(), 1);
}

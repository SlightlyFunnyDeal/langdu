//! The definition card: what it says, where it opens, and the keys
//! that switch and close it.

mod scroll;

use bevy_input::keyboard::Key;

use bevy_app::App;
use plurimus::ratatui_core::layout::{Rect, Size};
use plurimus::terminal::TerminalSize;

use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryFilter;
use plurimus::ui::stack::GlobalZIndex;
use plurimus::widget::UiStackIndex;
use plurimus::widgets::PopoverSide;

use super::{Popup, anchored};
use crate::ui::chrome::guard::Notice;
use crate::ui::chrome::layout::Slot;
use crate::ui::chrome::overlay::Backdrop;
use crate::ui::chrome::toast::TOAST_Z;
use crate::ui::reading::layout::Orientation;
use crate::ui::test_harness::{
    click_at, drawn_cell, fixture_session, headless_app, headless_app_over, page_index, placed_at,
    popup, read_text, settle, symbol_at,
};
use plurimus::testing::{character, composed_frame, press_key};

/// Opens the popup and lets it place itself: it is spawned on one tick
/// and anchored against the word on the next.
fn open_popup(app: &mut bevy_app::App) {
    press_key(app, Key::Enter);
    settle(app);
    settle(app);
}

/// Every column of the page's top row the card has no room beside on
/// either side, in a terminal `width` cells across.
fn columns_without_room(app: &App, width: u16) -> Vec<(u16, u16)> {
    let page = placed_at(app, Slot::Page);
    let card = 44;
    (page.left()..page.right())
        .filter(|x| *x < card && x + 2 + card > width)
        .map(|x| (x, page.top()))
        .filter(|(x, y)| !symbol_at(app, *x, *y).trim().is_empty())
        .collect()
}

/// A first line holding one glyph no other line does, thirty lines
/// alike, and a last line holding another: enough that in columns the
/// last stands well clear of the page's right edge.
fn many_lines() -> String {
    format!(
        "天地玄黃。\n{}我們去公園散步。",
        "今天天氣很好。\n".repeat(30)
    )
}

/// `many_lines` read in a terminal of `size`, in vertical columns where
/// `is_vertical`.
fn sized_app(size: TerminalSize, is_vertical: bool) -> App {
    let mut app = headless_app();
    app.insert_resource(size);
    settle(&mut app);
    read_text(&mut app, &many_lines());
    if is_vertical {
        press_key(&mut app, character('v'));
    }
    settle(&mut app);
    app
}

/// The card opened on the word drawn at a cell, by a click on it.
fn card_at(app: &mut App, (x, y): (u16, u16)) -> Rect {
    click_at(app, x, y);
    settle(app);
    open_popup(app);
    let card = popup(app).expect("the card stands");
    assert!(!card.is_empty(), "the card was placed nowhere");
    card
}

/// The card opened on the word `glyph` begins, and the cell the glyph is
/// drawn in.
fn card_on(app: &mut App, glyph: &str) -> (Rect, (u16, u16)) {
    let cell = drawn_cell(app, glyph);
    (card_at(app, cell), cell)
}

/// Wide enough that the centred page column starts further in than it is
/// wide.
const WIDE: TerminalSize = TerminalSize::new(240, 64);

#[test]
fn the_card_opens_on_the_row_above_its_word() {
    let mut app = sized_app(WIDE, false);
    let (card, (x, y)) = card_on(&mut app, "公");

    assert_eq!(card.bottom(), y, "{card:?} over the word at {x},{y}");
    assert!((card.left()..card.right()).contains(&x), "{card:?}");
}

#[test]
fn a_word_on_the_first_line_is_not_covered_by_its_card() {
    let mut app = sized_app(WIDE, false);
    let (card, (x, y)) = card_on(&mut app, "玄");

    let word = Rect::new(x, y, 2, 1);
    assert!(!card.intersects(word), "{card:?} over the word at {x},{y}");
}

/// Whichever line the word is on, and so however nearly the card fits above
/// it: the row over the page is the frame's head, not room.
#[test]
fn a_card_with_room_below_keeps_off_the_frames_head() {
    let mut app = sized_app(TerminalSize::new(80, 24), false);
    let page = placed_at(&app, Slot::Page);

    for y in page.top()..page.top() + 12 {
        let x = (page.left()..page.right())
            .find(|x| !symbol_at(&app, *x, y).trim().is_empty())
            .expect("a line of text");
        let card = card_at(&mut app, (x, y));
        assert!(card.top() >= page.top(), "{card:?} for the word on {y}");
        press_key(&mut app, Key::Escape);
        settle(&mut app);
    }
}

/// Below would be no better there, and would cover the hints, which name the
/// card's keys.
#[test]
fn a_card_too_tall_for_either_side_stays_above() {
    let (screen, body) = (Rect::new(0, 0, 80, 24), Rect::new(1, 1, 78, 21));
    let side = |height| {
        let (glyph, card) = (Rect::new(4, 10, 2, 1), Size::new(44, height));
        anchored(Orientation::Horizontal, glyph, card, screen, body)
    };

    assert_eq!(side(9), PopoverSide::Top);
    assert_eq!(side(10), PopoverSide::Bottom);
    assert_eq!(side(21), PopoverSide::Top);
}

/// Beside the column, over the columns read before it, and clear of
/// both cells of the glyph.
#[test]
fn in_columns_the_card_opens_right_of_its_word() {
    let mut app = sized_app(WIDE, true);
    let (card, (x, y)) = card_on(&mut app, "公");

    assert_eq!(card.left(), x + 2, "{card:?} beside the word at {x},{y}");
}

/// The first column stands at the page's right edge, which in the
/// smallest terminal leaves no card's width beside it.
#[test]
fn in_columns_with_no_room_right_the_card_opens_left_of_its_word() {
    let mut app = sized_app(TerminalSize::new(100, 30), true);
    let (card, (x, y)) = card_on(&mut app, "玄");

    assert_eq!(card.right(), x, "{card:?} beside the word at {x},{y}");
}

#[test]
fn enter_opens_what_the_word_means_and_closes_it_again() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");

    open_popup(&mut app);
    let open = composed_frame(&app);
    assert!(open.contains("today"), "{open}");

    press_key(&mut app, Key::Enter);
    assert!(!composed_frame(&app).contains("today"));
}

/// Esc closes the card as every other overlay closes, and over a page
/// with none open it leaves the reader where it was.
#[test]
fn escape_closes_the_card_and_does_nothing_without_one() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");

    open_popup(&mut app);
    assert!(popup(&mut app).is_some(), "the card did not open");
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert!(popup(&mut app).is_none(), "Esc left the card open");

    let before = composed_frame(&app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert!(popup(&mut app).is_none());
    assert_eq!(
        composed_frame(&app),
        before,
        "Esc without a card changed the page"
    );
}

/// 好 is in the fixture twice, as hǎo and as hào, and the smallest
/// screen the frame is laid out in has room for both readings at once.
#[test]
fn it_shows_every_sense_of_a_word_with_more_than_one() {
    let mut app = headless_app();
    read_text(&mut app, "好");

    open_popup(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains("hǎo"), "{frame}");
    assert!(frame.contains("hào"), "{frame}");
    assert!(
        !frame.contains("還 有"),
        "it scrolled with room to spare: {frame}"
    );
}

/// The page beneath keeps its own paging keys once the definition is
/// closed again.
#[test]
fn paging_turns_the_page_again_once_the_popup_is_closed() {
    let mut app = headless_app();
    read_text(&mut app, &"今天天氣很好。".repeat(120));

    open_popup(&mut app);
    press_key(&mut app, Key::PageDown);
    assert_eq!(page_index(&app), 0, "a page turned under an open popup");

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    press_key(&mut app, Key::PageDown);
    assert_eq!(page_index(&app), 1);
}

#[test]
fn it_says_so_when_the_dictionary_has_nothing() {
    let mut app = headless_app();
    read_text(&mut app, "龘");

    open_popup(&mut app);
    let frame = composed_frame(&app);

    assert!(frame.contains("字 典 查 無 此 詞"), "{frame}");
}

/// A paragraph draws only the cells its text reaches, so a popup that
/// did not blank its area first would show the page through every line
/// that falls short of the box.
#[test]
fn the_page_does_not_show_through_it() {
    let mut app = headless_app();
    read_text(&mut app, &"今天天氣很好。".repeat(12));

    open_popup(&mut app);
    let frame = composed_frame(&app);

    // A row the popup crosses is the frame's border, the page's margin
    // and the text before the popup, then the popup between its own. The
    // heading names the word, 今天, so the page is told by the rest of it.
    let inside: String = frame
        .lines()
        .filter_map(|row| {
            row.split('│')
                .nth(2)
                .filter(|_| row.matches('│').count() >= 4)
        })
        .collect();
    let bled: Vec<char> = inside
        .chars()
        .filter(|glyph| "氣很好。".contains(*glyph))
        .collect();

    assert!(
        bled.is_empty(),
        "the page showed through: {bled:?}\n{frame}"
    );
}

#[test]
fn it_follows_the_focus_while_it_is_open() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");

    open_popup(&mut app);
    assert!(composed_frame(&app).contains("today"));

    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(!frame.contains("today"), "{frame}");
    assert!(frame.contains("weather"), "{frame}");
}

/// A word two dictionaries hold, on the shelf the fixture puts the
/// added one after CC-CEDICT on.
fn shelved_app(text: &str) -> bevy_app::App {
    let mut app = headless_app_over(
        crate::client::fixtures::fixture_shelved_reader(),
        None,
        fixture_session(None),
    );
    read_text(&mut app, text);
    app
}

/// The card's foot names the dictionary shown and how many hold the word,
/// and d steps on to the next, D back.
#[test]
fn a_word_two_dictionaries_hold_names_the_one_shown_and_d_switches() {
    let mut app = shelved_app("好");
    open_popup(&mut app);
    let first = composed_frame(&app);
    assert!(first.contains("‹ CC-CEDICT  1/2 ›"), "{first}");
    assert!(first.contains("1. good"), "{first}");

    press_key(&mut app, character('d'));
    settle(&mut app);
    let second = composed_frame(&app);
    assert!(second.contains("字 詞 小 典   2/2 ›"), "{second}");
    assert!(second.contains("fine, said the added one"), "{second}");
    assert!(!second.contains("1. good"), "{second}");

    press_key(&mut app, character('D'));
    settle(&mut app);
    assert!(composed_frame(&app).contains("1. good"));
}

/// The dictionary switched to stays for the next word it holds, and a
/// word it lacks shows the first that holds it instead.
#[test]
fn the_dictionary_switched_to_stays_while_it_holds_the_word() {
    let mut app = shelved_app("好天氣今天");
    open_popup(&mut app);
    press_key(&mut app, character('d'));
    settle(&mut app);

    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    let weather = composed_frame(&app);
    assert!(weather.contains("the sky, said the added one"), "{weather}");

    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    let today = composed_frame(&app);
    assert!(today.contains("today"), "{today}");
}

#[test]
fn d_does_nothing_with_the_card_closed() {
    let mut app = shelved_app("好");
    press_key(&mut app, character('d'));
    settle(&mut app);
    open_popup(&mut app);
    assert!(composed_frame(&app).contains("1. good"));
}

/// In the smallest terminal some columns have no card's width on either
/// side, and there the card opens over or under the column instead.
#[test]
fn in_columns_with_no_room_either_side_the_card_clears_its_word() {
    let mut app = sized_app(TerminalSize::new(80, 24), true);
    let cramped = columns_without_room(&app, 80);
    assert!(
        !cramped.is_empty(),
        "no column stands where neither side fits"
    );
    for (x, y) in cramped {
        click_at(&mut app, x, y);
        settle(&mut app);
        open_popup(&mut app);
        let card = popup(&mut app).expect("the card stands");

        let word = Rect::new(x, y, 2, 1);
        assert!(!card.intersects(word), "{card:?} over the word at {x},{y}");
        press_key(&mut app, Key::Enter);
        settle(&mut app);
    }
}

/// Where the one entity `F` passes is stacked.
fn stacked<F: QueryFilter>(app: &mut App) -> u32 {
    let world = app.world_mut();
    let mut stacked = world.query_filtered::<&UiStackIndex, F>();
    stacked.single(world).expect("one is spawned").0
}

/// An overlay opened while the card is up draws over it, news over both,
/// and the size guard's notice over everything.
#[test]
fn an_overlay_news_and_the_notice_stand_over_the_card() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    open_popup(&mut app);
    crate::ui::test_harness::jobs_screen(&mut app);
    settle(&mut app);

    let card = stacked::<With<Popup>>(&mut app);
    let overlay = stacked::<With<Backdrop>>(&mut app);
    let world = app.world_mut();
    let mut ordered = world.query::<(&UiStackIndex, &GlobalZIndex)>();
    let news = ordered
        .iter(world)
        .find(|(_, order)| **order == TOAST_Z)
        .map(|(stacked, _)| stacked.0);
    let notice = stacked::<With<Notice>>(&mut app);

    assert!(card < overlay, "the card {card} over the overlay {overlay}");
    assert!(news.is_some_and(|news| overlay < news && news < notice));
}

/// With pinyin under each line, a card opened on the first line - where
/// it has no room above and opens below - leaves the focused word's
/// own reading in view.
#[test]
fn a_card_on_the_first_line_leaves_its_words_pinyin_showing() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    press_key(&mut app, character('y'));

    open_popup(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains("today"), "{frame}");
    let reading_row = frame.lines().nth(2).unwrap_or_default();
    assert!(reading_row.contains("jīn"), "{frame}");
}

/// A click on the foot's arrows steps through the dictionaries, as d and
/// D do.
#[test]
fn a_click_on_the_switchers_arrows_steps_through_the_dictionaries() {
    let mut app = shelved_app("好");
    open_popup(&mut app);
    let on = drawn_cell(&app, "›");
    click_at(&mut app, on.0, on.1);
    settle(&mut app);
    assert!(composed_frame(&app).contains("2/2"));

    let back = drawn_cell(&app, "‹");
    click_at(&mut app, back.0, back.1);
    settle(&mut app);
    assert!(composed_frame(&app).contains("1/2"));
}

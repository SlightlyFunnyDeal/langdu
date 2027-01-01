//! Where the node tree places each widget, and that the pointer finds it there.

use bevy_app::App;
use bevy_ecs::prelude::{Children, Component, With};
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::layout::Rect;
use plurimus::terminal::TerminalSize;
use plurimus::ui::node::ComputedNodeRect;
use plurimus::widget::UiArea;

use plurimus::ui::scroll::ScrollOffset;
use plurimus::widgets::ActiveDescendant;

use super::Slot;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::open::PasteEditor;
use crate::ui::queue::board::{BoardRow, JobsTable};
use crate::ui::queue::jobs::Jobs;
use crate::ui::reading::page::Pages;
use crate::ui::reading::toc::ContentsList;
use crate::ui::test_harness::{
    click_at, fixture_book, headless_book_app, jobs_screen, page_rows, placed_at, queue_text,
    run_command, settle, symbol_at, voiced, wheel_at,
};
use crate::ui::test_harness::{is_open, marked, open_paste};
use plurimus::testing::{character, composed_frame, press_key};

/// Where each widget is drawn at one size.
struct Expected {
    size: TerminalSize,
    hints: Rect,
    body: Rect,
    page: Rect,
    paste: Rect,
    page_beside_contents: Rect,
    contents_right: Rect,
    page_right_of_contents: Rect,
    contents_left: Rect,
    page_over_the_pane: Rect,
    contents_over_the_pane: Rect,
    pane: Rect,
}

const SIZES: [Expected; 2] = [
    Expected {
        size: TerminalSize::new(80, 24),
        hints: Rect::new(0, 23, 80, 1),
        body: Rect::new(1, 1, 78, 21),
        page: Rect::new(4, 1, 72, 21),
        paste: Rect::new(6, 2, 68, 18),
        page_beside_contents: Rect::new(3, 1, 58, 21),
        contents_right: Rect::new(64, 2, 14, 19),
        page_right_of_contents: Rect::new(19, 1, 58, 21),
        contents_left: Rect::new(2, 2, 14, 19),
        page_over_the_pane: Rect::new(3, 1, 58, 17),
        contents_over_the_pane: Rect::new(64, 2, 14, 15),
        pane: Rect::new(1, 18, 78, 4),
    },
    Expected {
        size: TerminalSize::new(120, 40),
        hints: Rect::new(0, 39, 120, 1),
        body: Rect::new(1, 1, 118, 37),
        page: Rect::new(24, 1, 72, 37),
        paste: Rect::new(26, 10, 68, 18),
        page_beside_contents: Rect::new(16, 1, 72, 37),
        contents_right: Rect::new(104, 2, 14, 35),
        page_right_of_contents: Rect::new(19, 1, 98, 36),
        contents_left: Rect::new(2, 2, 14, 35),
        page_over_the_pane: Rect::new(16, 1, 72, 33),
        contents_over_the_pane: Rect::new(104, 2, 14, 31),
        pane: Rect::new(1, 34, 118, 4),
    },
];

fn app_at(size: TerminalSize) -> App {
    let text = "今天天氣很好。你好世界。".repeat(220);
    let mut app = headless_book_app(Some(fixture_book(&[&text, &text])));
    resize(&mut app, size);
    app
}

fn resize(app: &mut App, size: TerminalSize) {
    app.insert_resource(size);
    settle(app);
}

/// A widget's area is its node's rect: the screen's camera is the whole
/// terminal, so the two speak in the same cells.
fn assert_placed_by_nodes(app: &App) {
    let mut placed = app
        .world()
        .try_query::<(&ComputedNodeRect, &UiArea)>()
        .expect("nodes are laid out");
    for (node, area) in placed.iter(app.world()) {
        assert_eq!(*area, UiArea::Fixed(node.rect));
    }
}

fn assert_reading(app: &App, expected: &Expected) {
    assert_placed_by_nodes(app);
    assert_eq!(placed_at(app, Slot::Hints), expected.hints);
    assert_eq!(placed_at(app, Slot::Page), expected.page);
    assert_eq!(placed_at(app, Slot::Translation), Rect::ZERO);
}

fn assert_docked(app: &mut App, expected: &Expected) {
    press_key(app, character('t'));
    assert_placed_by_nodes(app);
    assert_eq!(placed_at(app, Slot::Page), expected.page_beside_contents);
    assert_eq!(marked::<ContentsList>(app), expected.contents_right);
    run_command(app, "orientation-toggle");
    assert_eq!(placed_at(app, Slot::Page), expected.page_right_of_contents);
    assert_eq!(marked::<ContentsList>(app), expected.contents_left);
    run_command(app, "orientation-toggle");
}

fn assert_divided_by_the_pane(app: &mut App, expected: &Expected) {
    run_command(app, "translation-toggle");
    assert_placed_by_nodes(app);
    assert_eq!(placed_at(app, Slot::Page), expected.page_over_the_pane);
    assert_eq!(marked::<ContentsList>(app), expected.contents_over_the_pane);
    assert_eq!(placed_at(app, Slot::Translation), expected.pane);
    run_command(app, "translation-toggle");
    run_command(app, "contents-close");
    assert_eq!(placed_at(app, Slot::Page), expected.page);
}

fn assert_overlays(app: &mut App, expected: &Expected) {
    open_paste(app);
    settle(app);
    assert_eq!(marked::<PasteEditor>(app), expected.paste);
    assert_eq!(
        placed_at(app, Slot::Page),
        expected.page,
        "the overlay moved the page"
    );
    press_key(app, Key::Escape);
    press_key(app, character(','));
    press_key(app, character(']'));
    settle(app);
    let table = marked::<JobsTable>(app);
    assert!(
        expected.body.contains(table.as_position()) && table.width < expected.body.width,
        "the jobs are not a box over the page: {table:?}"
    );
    assert_eq!(
        placed_at(app, Slot::Page),
        expected.page,
        "the jobs moved the page"
    );
    press_key(app, Key::Escape);
    assert!(!is_open::<JobsTable>(app), "Esc left the jobs standing");
}

/// The page and its two panes, the hints and the overlays sit inside the
/// frame where its head and the hints leave room, at either size.
#[test]
fn every_widget_is_placed_where_the_divided_screen_put_it() {
    for expected in &SIZES {
        let mut app = app_at(expected.size);
        assert_reading(&app, expected);
        assert_docked(&mut app, expected);
        assert_divided_by_the_pane(&mut app, expected);
        assert_overlays(&mut app, expected);
    }
}

/// A resize places everything again on the tick it lands, and the page
/// is laid out over what it was given rather than what it had.
#[test]
fn a_resize_places_every_widget_again() {
    let [small, large] = &SIZES;
    let mut app = app_at(small.size);
    let pages = app.world().resource::<Pages>().count();

    resize(&mut app, large.size);

    assert_reading(&app, large);
    assert!(app.world().resource::<Pages>().count() < pages);
    resize(&mut app, small.size);
    assert_reading(&app, small);
}

/// Which of the rows of the list marked `M` its cursor is on, counted
/// among all its children.
fn cursor_row<M: Component>(app: &mut App) -> Option<usize> {
    let world = app.world_mut();
    let mut lists = world.query_filtered::<(&ActiveDescendant, &Children), With<M>>();
    let (cursor, children) = lists.single(world).expect("one list");
    children.iter().position(|row| Some(*row) == cursor.0)
}

/// A click lands on the row drawn under the pointer, so the list is picked
/// where its node put it: one click puts the cursor on the second row,
/// and a second click on it opens the second chapter.
#[test]
fn a_click_on_a_contents_row_picks_it_and_a_second_opens_it() {
    let mut app = app_at(SIZES[0].size);
    press_key(&mut app, character('t'));
    let list = marked::<ContentsList>(&app);

    click_at(&mut app, list.x + 2, list.y + 1);
    assert_eq!(
        app.world().resource::<Opened>().index(),
        0,
        "one click opened it"
    );
    assert_eq!(cursor_row::<ContentsList>(&mut app), Some(1));

    click_at(&mut app, list.x + 2, list.y + 1);
    assert_eq!(app.world().resource::<Opened>().index(), 1);
}

/// And the table's: a click on its second row puts the cursor there.
#[test]
fn a_click_on_a_job_puts_the_cursor_on_the_row_drawn_there() {
    let mut app = voiced(headless_book_app(None));
    queue_text(&mut app, "今天天氣很好。你好世界。");
    run_command(&mut app, "translate-chapter");
    jobs_screen(&mut app);
    let table = marked::<JobsTable>(&app);
    let second = app.world().resource::<Jobs>().rows()[1].id();

    click_at(&mut app, table.x + 2, table.y + 1);

    let mut cursor = app
        .world()
        .try_query_filtered::<&ActiveDescendant, With<JobsTable>>()
        .expect("the table is spawned");
    let under = cursor.single(app.world()).expect("one table").0;
    let row = under.and_then(|row| app.world().get::<BoardRow>(row));
    assert_eq!(
        row.copied(),
        Some(BoardRow::Job(second)),
        "{}",
        composed_frame(&app)
    );
}

/// A queue longer than its table scrolls under the wheel, a row a notch.
#[test]
fn the_wheel_scrolls_a_long_queue() {
    let chapters = ["今天天氣很好。"; 30];
    let mut app = voiced(headless_book_app(Some(fixture_book(&chapters))));
    run_command(&mut app, "queue-book");
    jobs_screen(&mut app);
    let table = marked::<JobsTable>(&app);
    let offset = |app: &App| {
        let mut offsets = app
            .world()
            .try_query_filtered::<&ScrollOffset, With<JobsTable>>()
            .expect("the table is spawned");
        offsets.single(app.world()).expect("one table").0.y
    };
    assert_eq!(
        offset(&app),
        0,
        "it opened scrolled: {}",
        composed_frame(&app)
    );

    wheel_at(&mut app, table.x + 2, table.y + 2, true);
    wheel_at(&mut app, table.x + 2, table.y + 2, true);

    assert_eq!(offset(&app), 2, "{}", composed_frame(&app));
}

/// A wide terminal shows a page of the measure, centred between margins,
/// rather than a line running the whole width.
#[test]
fn a_wide_terminal_keeps_the_pages_margin_and_measure() {
    let wide = &SIZES[1];
    let mut app = app_at(wide.size);
    settle(&mut app);
    let page = placed_at(&app, Slot::Page);

    let longest = page_rows(&app)
        .iter()
        .map(|row| row.trim_end().chars().count())
        .max()
        .unwrap_or(0);
    assert!(longest <= 36, "a line of {longest} characters");
    assert!(longest > 30, "the page set no full line: {longest}");
    for x in wide.body.x..page.x {
        assert_eq!(
            symbol_at(&app, x, page.y),
            " ",
            "the margin at {x} is drawn on"
        );
    }
}

/// Where the measure does not hold the page in, the margin still does:
/// beside the contents the page starts two cells inside the frame.
#[test]
fn the_page_keeps_its_margin_where_the_measure_does_not_bind() {
    let narrow = &SIZES[0];
    let mut app = app_at(narrow.size);
    press_key(&mut app, character('t'));
    settle(&mut app);

    let page = placed_at(&app, Slot::Page);
    assert_eq!(page.x, narrow.body.x + 2, "{page:?}");
    let text_starts = (page.x..page.right()).find(|x| symbol_at(&app, *x, page.y) != " ");
    assert_eq!(
        text_starts,
        Some(page.x),
        "the text does not start the page"
    );
    assert_eq!(symbol_at(&app, narrow.body.x, page.y), " ");
}

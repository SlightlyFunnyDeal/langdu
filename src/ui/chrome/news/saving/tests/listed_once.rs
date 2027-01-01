//! A saved article listed once, by the row that leads the news, and the pick
//! kept on its own item as another's comes and goes.

use bevy_input::keyboard::Key;

use crate::client::news::default_feeds;
use crate::ui::chrome::news::tests::{answered, feed, fetched, opened, shown};
use crate::ui::chrome::news::{News, NewsReach};
use crate::ui::test_harness::{confirm, settle};
use plurimus::testing::{character, press_key};

use super::{TYPHOON, kept_typhoon, landed, picked, saved, typhoon_page};

/// An item newer than the typhoon's, and one older.
const STOCKS: &str = "股市大漲";
const LANTERNS: &str = "燈會開幕";

/// A saved article's item is left out while its ★ row is shown, and listed
/// by its own source alone, and again once the article is taken off.
#[test]
fn a_saved_article_is_listed_once() {
    let mut app = answered(&[(TYPHOON, 3)], &[(STOCKS, 1)]);
    opened(&mut app);

    landed(&mut app, &typhoon_page());

    assert_eq!(shown(&app), [STOCKS]);
    press_key(&mut app, Key::Tab);
    assert_eq!(shown(&app), [TYPHOON]);
    for _ in 0..default_feeds().len() {
        press_key(&mut app, Key::Tab);
    }
    assert_eq!(shown(&app), [STOCKS]);

    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, character('x'));
    confirm(&mut app);
    settle(&mut app);
    assert_eq!(shown(&app), [STOCKS, TYPHOON]);
}

/// Reading a saved article from its ★ row opens its feed's item, which would
/// otherwise come back unread when the article is taken off.
#[test]
fn an_article_read_from_its_saved_row_is_remembered_as_opened() {
    let mut app = kept_typhoon("listed-once-read", &[(TYPHOON, 3), (STOCKS, 1)]);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('l'));
    settle(&mut app);
    for _ in 0..2 {
        press_key(&mut app, Key::ArrowUp);
    }

    press_key(&mut app, Key::Enter);

    let news = app.world().resource::<News>();
    assert!(news.is_seen(&format!("urn:{TYPHOON}")));
    assert!(!news.is_seen(&format!("urn:{STOCKS}")));
}

/// The pick stays on its item when one above or below it is saved, goes on
/// to the next when its own is, and to the one before where it was the last.
#[test]
fn the_pick_keeps_its_item_as_another_is_saved() {
    let items = [(STOCKS, 1), (TYPHOON, 3), (LANTERNS, 5), ("花季開始", 7)];
    for (listed, from, to) in [(4, 0, 1), (4, 1, 2), (4, 2, 2), (2, 1, 1)] {
        let mut app = answered(&items[..listed], &[]);
        opened(&mut app);
        for _ in 0..from {
            press_key(&mut app, Key::ArrowDown);
        }
        settle(&mut app);

        landed(&mut app, &typhoon_page());

        assert_eq!(picked(&mut app), to, "from {from} of {listed}");
    }
}

/// A page two feeds list goes from both places at once, and the pick, on
/// either, goes to the next that is left.
#[test]
fn the_pick_goes_on_past_both_feeds_items_for_the_page_saved() {
    for from in [1, 2] {
        let mut app = answered(
            &[(STOCKS, 1), (TYPHOON, 3), (LANTERNS, 5)],
            &[(TYPHOON, 3), ("花季開始", 7)],
        );
        opened(&mut app);
        for _ in 0..from {
            press_key(&mut app, Key::ArrowDown);
        }
        settle(&mut app);

        landed(&mut app, &typhoon_page());

        assert_eq!(picked(&mut app), 2, "from {from}");
    }
}

/// Two feeds listing one item are told apart, so the pick on the second does
/// not go to the first.
#[test]
fn the_pick_keeps_to_its_own_feeds_item() {
    let mut app = answered(&[(TYPHOON, 3), (LANTERNS, 5)], &[(LANTERNS, 5)]);
    opened(&mut app);
    for _ in 0..2 {
        press_key(&mut app, Key::ArrowDown);
    }
    settle(&mut app);

    landed(&mut app, &typhoon_page());

    assert_eq!(picked(&mut app), 2);
}

/// What a refresh that finds a newer item leaves picked, from the row `from`
/// rows down the list.
fn picked_after_refresh(from: usize) -> usize {
    let mut app = answered(&[(STOCKS, 1), (TYPHOON, 3), (LANTERNS, 5)], &[]);
    opened(&mut app);
    for _ in 0..from {
        press_key(&mut app, Key::ArrowDown);
    }
    settle(&mut app);
    let newer = feed(&[("花季開始", 0), (STOCKS, 1), (TYPHOON, 3), (LANTERNS, 5)]);
    app.insert_resource(NewsReach::canned(&[(&default_feeds()[0].url, &newer)]));

    press_key(&mut app, character('r'));
    fetched(&mut app);

    assert_eq!(shown(&app).len(), 4);
    picked(&mut app)
}

/// A refresh that lists a newer item above the one picked leaves the pick on
/// that item, and a pick at the top of the items at the top.
#[test]
fn a_refresh_keeps_the_item_in_hand() {
    assert_eq!(picked_after_refresh(1), 2);
    assert_eq!(picked_after_refresh(2), 3);
    assert_eq!(picked_after_refresh(0), 0);
}

/// Narrowing the list keeps the pick on its item where that source has it.
#[test]
fn narrowing_the_list_keeps_the_item_in_hand() {
    let mut app = answered(&[(TYPHOON, 3), (LANTERNS, 5)], &[(STOCKS, 1)]);
    opened(&mut app);
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);

    press_key(&mut app, Key::Tab);
    settle(&mut app);

    assert_eq!(shown(&app), [TYPHOON, LANTERNS]);
    assert_eq!(picked(&mut app), 0);
}

/// A save landing leads the list, and a pick on the saved article that led it
/// goes down with that article; taken off, its row is the next one's.
#[test]
fn a_save_landing_keeps_the_saved_article_in_hand() {
    let mut app = answered(&[(STOCKS, 1)], &[]);
    opened(&mut app);
    landed(&mut app, "https://news.example/first");
    press_key(&mut app, Key::ArrowUp);
    settle(&mut app);
    assert_eq!(picked(&mut app), 0);

    landed(&mut app, "https://news.example/second");

    assert_eq!(picked(&mut app), 1);
    press_key(&mut app, character('x'));
    confirm(&mut app);
    settle(&mut app);
    assert_eq!(saved(&app)[0].0, "https://news.example/second");
    assert_eq!(picked(&mut app), 1);
}

//! What can be fetched as the Dictionaries tab lists it, and what each key
//! does there.

use bevy_app::App;
use bevy_input::keyboard::Key;

use super::{Category, Group, Row, Rows};
use crate::client::fetch::Fetchable;
use crate::client::shelf::Shelved;
use crate::ui::book::pieces::{Pieces, Underway, called};
use crate::ui::chrome::dictionaries::DictionariesList;
use crate::ui::chrome::dictionaries::tests::{opened, shelf};
use crate::ui::chrome::overlay::Pick;
use crate::ui::settings::{Preferences, Screen};
use crate::ui::test_harness::{
    arriving, fetch_ended, fetch_started, is_asking, last_row, line_with, said, settle,
    staged_dictionary, temp_dir,
};
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, composed_frame, press_key, press_key_with};

/// A row of the reader's list, called `name` and fetched as `fetched`.
fn row(name: &str, fetched: Option<&str>) -> Shelved {
    Shelved {
        name: name.to_owned(),
        file: Some(format!("{name}.ldict")),
        is_enabled: true,
        fetched: fetched.map(str::to_owned),
    }
}

fn press_down(app: &mut App, times: usize) {
    for _ in 0..times {
        press_key(app, Key::ArrowDown);
    }
    settle(app);
}

/// The row the pick is on.
fn in_hand(app: &mut App) -> Option<Row> {
    let world = app.world_mut();
    let mut lists = world.query::<(&DictionariesList, &Pick, &Rows)>();
    let (_, pick, rows) = lists.single(world).expect("the list is open");
    rows.0.get(pick.at()).copied()
}

/// A dictionary added to the fetches and to no group would be offered
/// nowhere.
#[test]
fn every_dictionary_is_in_one_group() {
    let mut grouped: Vec<_> = Group::ALL
        .iter()
        .flat_map(|group| group.holds())
        .map(|what| what.name())
        .collect();
    let mut fetched: Vec<_> = Fetchable::ALL
        .iter()
        .filter(|what| what.dictionary_name().is_some())
        .map(|what| what.name())
        .collect();
    grouped.sort_unstable();
    fetched.sort_unstable();
    assert_eq!(grouped, fetched);
}

/// One the reader has, by the fetch its row records or by its name alone,
/// is not offered again.
#[test]
fn what_is_listed_is_not_offered() {
    let guangyun = Fetchable::Guangyun.dictionary_name().expect("it is one");
    let rows = Rows::of(&[
        Shelved::cedict(true),
        row("A name of my own", Some("kangxi")),
        row(guangyun, None),
        row("3", Some("cnotes-classical")),
    ]);
    assert!(!rows.0.contains(&Row::Offered(Fetchable::Kangxi)));
    assert!(!rows.0.contains(&Row::Offered(Fetchable::Guangyun)));
    assert!(rows.0.contains(&Row::Offered(Fetchable::Yupian)));
}

/// The reader's own come first, in their order, which is the card's; the
/// rest follow by category, and by name within one.
#[test]
fn the_rest_follow_the_readers_own_by_category_then_name() {
    let rows = Rows::of(&[row("Mine", None), Shelved::cedict(true)]);
    assert_eq!(rows.0[..2], [Row::Listed(0), Row::Listed(1)]);

    let offered: Vec<(Group, String)> = rows.0[2..]
        .iter()
        .map(|row| match *row {
            Row::Offered(what) => (Group::of(what).expect("grouped"), called(what)),
            Row::Listed(_) => panic!("a listed row among the offered: {rows:?}"),
        })
        .collect();
    let mut sorted = offered.clone();
    sorted.sort_by_key(|(group, name)| {
        let place = Group::ALL.iter().position(|one| one == group);
        (place, name.clone())
    });
    assert_eq!(offered, sorted);
    assert_eq!(
        offered.len(),
        Fetchable::ALL
            .iter()
            .filter(|what| what.dictionary_name().is_some())
            .count()
    );
}

/// A row says where it came from: CC-CEDICT is built in, a fetch is of its
/// group, by the fetch it records or by its name alone, and anything else
/// the reader imported.
#[test]
fn a_rows_category_is_where_it_came_from() {
    let kangxi = Fetchable::Kangxi.dictionary_name().expect("it is one");
    for (row, category) in [
        (Shelved::cedict(true), Category::BuiltIn),
        (
            row("Renamed", Some("moe-revised")),
            Category::Fetched(Group::Mandarin),
        ),
        (row(kangxi, None), Category::Fetched(Group::Classical)),
        (row("My Wenlin export", None), Category::Custom),
        (row("Gone", Some("no-such-fetch")), Category::Custom),
    ] {
        assert_eq!(Category::of(&row), category, "{}", row.name);
    }
}

/// Under the reader's own, each is listed with what it would take and what
/// it is, and Enter downloads it with nothing asked.
#[test]
fn enter_downloads_the_dictionary_in_hand() {
    let mut app = opened();
    press_down(&mut app, 2);
    assert_eq!(
        in_hand(&mut app),
        Some(Row::Offered(Fetchable::MoeConcised))
    );
    let frame = composed_frame(&app);
    let named = line_with(&frame, "國 語 辭 典 簡 編 本");
    assert!(named.contains(" MB"), "{frame}");
    assert!(frame.contains("教 育 部 《 國 語"), "{frame}");
    let hints = last_row(&app);
    assert!(hints.contains("Enter 下 載"), "{hints}");
    assert!(hints.contains("Esc 關 閉"), "{hints}");

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(!is_asking(&app));
    let double = arriving(&mut app, 42);

    assert_eq!(double.what, Fetchable::MoeConcised);
    let frame = composed_frame(&app);
    let named = line_with(&frame, "國 語 辭 典 簡 編 本");
    assert!(named.contains("42%"), "{frame}");
}

/// One that has arrived goes up to the reader's list. A pick on another
/// stays on it, though it has moved down a row, so that Enter never
/// downloads what was not in hand.
#[test]
fn the_pick_stays_on_its_dictionary_while_another_arrives() {
    let mut app = opened();
    press_down(&mut app, 4);
    press_key(&mut app, Key::Enter);
    let double = arriving(&mut app, 42);
    assert_eq!(double.what, Fetchable::MoeRevised);
    press_key(&mut app, Key::ArrowUp);
    settle(&mut app);

    let dir = temp_dir("offered-arrived");
    let staged = staged_dictionary(&dir, "重編國語辭典修訂本");
    fetch_ended(&mut app, &double, Ok(Some(staged)));

    assert_eq!(shelf(&app).len(), 3);
    assert_eq!(in_hand(&mut app), Some(Row::Offered(Fetchable::MoeIdioms)));
    let _ = std::fs::remove_dir_all(dir);
}

/// What changes the reader's list does nothing to one that is not on it,
/// where the last of the list was once the nearest to the pick.
#[test]
fn one_to_download_is_not_enabled_moved_or_removed() {
    let mut app = opened();
    let before = shelf(&app);
    press_down(&mut app, 2);

    for key in [character(' '), character('x')] {
        press_key(&mut app, key);
        settle(&mut app);
    }
    press_key_with(&mut app, Key::ArrowUp, KeyModifiers::none().with_alt(true));
    settle(&mut app);

    assert_eq!(shelf(&app), before);
    assert!(!is_asking(&app));
    assert_eq!(said(&app), None);
}

/// Enter on one the reader has does nothing, and the pick goes past a
/// heading on its way to the next.
#[test]
fn enter_on_a_listed_one_downloads_nothing() {
    let mut app = opened();
    press_down(&mut app, 1);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(fetch_started(&app).is_none());

    press_down(&mut app, 4);
    assert_eq!(in_hand(&mut app), Some(Row::Offered(Fetchable::MoeTaigi)));
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    let pieces = app.world().resource::<Pieces>();
    let taigi = pieces.underway(Fetchable::MoeTaigi);
    assert_eq!(taigi, Some(Underway::Arriving(0)));
}

/// What a page fetches is its voice, and the dictionaries whose sites were
/// asked and let any page read them.
#[test]
fn a_page_fetches_what_was_found_to_be_open() {
    let open: Vec<&str> = (Fetchable::ALL.into_iter())
        .filter(|what| what.is_offered(true))
        .map(Fetchable::name)
        .collect();
    assert_eq!(
        open,
        [
            "primetts",
            "soothill",
            "nanshan",
            "dharmaraksa",
            "kangxi",
            "nti-terms",
            "nti-names",
            "huilin",
            "fgs-glossary",
            "cnotes-classical",
            "yupian",
            "guangyun",
        ]
    );
}

/// A page downloads what its publisher lets it, and says of the rest that the
/// reader's browser does, and that the file is then theirs to add.
#[test]
fn in_a_page_the_rest_are_added_by_hand() {
    let mut app = opened();
    (app.world_mut().resource_mut::<Preferences>()).draw_on(Screen::Page);
    press_down(&mut app, 2);
    assert_eq!(
        in_hand(&mut app),
        Some(Row::Offered(Fetchable::MoeConcised))
    );
    let frame = composed_frame(&app);
    let named = line_with(&frame, "國 語 辭 典 簡 編 本");
    assert!(named.contains("自 行 加 入"), "{frame}");
    assert!(frame.contains("發 行 者 不 讓 網 頁 讀 取"), "{frame}");

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(fetch_started(&app).is_none());
    assert!(said(&app).is_some_and(|said| said.contains("請按 a")));

    let rows = Rows::of(&shelf(&app)).0;
    let at = rows
        .iter()
        .position(|row| *row == Row::Offered(Fetchable::Kangxi));
    press_down(&mut app, at.expect("it is offered") - 2);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(fetch_started(&app).is_some());
}

/// With the last of the reader's list gone the pick stays on what is left
/// of it, before anything to download.
#[test]
fn a_pick_on_the_readers_list_stays_on_it() {
    let shelf = [Shelved::cedict(true), row("1", None), row("2", None)];
    let before = Rows::of(&shelf);
    let len = before.0.len();

    let last = Pick::first_of(len).picking(2);
    assert_eq!(Rows::of(&shelf[..2]).carried(last, &before).at(), 1);

    let first = Pick::first_of(len);
    assert_eq!(Rows::of(&shelf[..2]).carried(first, &before).at(), 0);
}

/// The one in hand arriving moves the pick on to the one after it still
/// to download.
#[test]
fn the_pick_goes_on_to_the_next_once_its_own_has_arrived() {
    let cedict = Shelved::cedict(true);
    let have = |fetched: &[&str]| {
        let rows = fetched.iter().map(|name| row(name, Some(name)));
        Rows::of(
            &std::iter::once(cedict.clone())
                .chain(rows)
                .collect::<Vec<_>>(),
        )
    };
    let on = |rows: &Rows, what: Fetchable| {
        let at = rows.0.iter().position(|row| *row == Row::Offered(what));
        Pick::first_of(rows.0.len()).picking(at.expect("it is offered"))
    };
    let after = |rows: &Rows, what: Fetchable| {
        let at = rows.0.iter().position(|row| *row == Row::Offered(what));
        rows.0.get(at.expect("it is offered") + 1).copied()
    };
    let before = have(&["moe-concised"]);
    let now = have(&["moe-concised", "moe-revised"]);
    let carried = now.carried(on(&before, Fetchable::MoeRevised), &before);
    assert_eq!(
        now.0.get(carried.at()).copied(),
        after(&before, Fetchable::MoeRevised)
    );

    let last = *before.0.last().expect("rows");
    let Row::Offered(last_offered) = last else {
        panic!("the last row is offered");
    };
    let done = have(&["moe-concised", "moe-revised", last_offered.name()]);
    let carried = done.carried(on(&now, last_offered), &now);
    assert_eq!(carried.at(), done.0.len() - 1, "the last stays in hand");
}

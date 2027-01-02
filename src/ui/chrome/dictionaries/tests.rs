//! The list of dictionaries: what it shows, and what each key does to it
//! and to the card.

use crate::client::fixtures::{FIXTURE_ADDED, fixture_shelved_reader};
use crate::client::shelf::Shelved;
use crate::dictionary::CEDICT;
use bevy_app::App;
use bevy_input::keyboard::Key;

use super::DictionariesRoot;
use crate::ui::chrome::confirm::tests::inside_the_dialog;
use crate::ui::chrome::keys::Holder;
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    LAST_CELL, fixture_session, harness_dictionaries, headless_app_over, holder, is_asking,
    is_open, line_with, read_text, resize, run_command, said, settle,
};
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, click, composed_frame, press_key, press_key_with};

/// Rows enough to run on under a dialog centred over the list.
const LONG_SHELF: usize = 16;

/// What a dictionary listed only to fill the list is called.
const FILLER: &str = "filler";

/// The added dictionary's row, as the shelved fixture lists it.
fn added(is_enabled: bool) -> Shelved {
    Shelved {
        name: FIXTURE_ADDED.to_owned(),
        file: Some("added.ldict".to_owned()),
        is_enabled,
        fetched: None,
    }
}

/// An app over both fixture dictionaries, listed CC-CEDICT first, with
/// the list open.
pub(super) fn opened() -> App {
    opened_over(vec![Shelved::cedict(true), added(true)])
}

/// The same, listing `shelf`.
fn opened_over(shelf: Vec<Shelved>) -> App {
    let mut settings = fixture_session(None).preferences.settings().clone();
    settings.dictionaries = shelf;
    let preferences = Preferences::new(
        settings,
        None,
        harness_dictionaries(),
        crate::common::i18n::Locale::ZhHant,
        None,
    );
    opened_with(preferences)
}

/// An app over both fixture dictionaries, holding `preferences`, with the
/// list open.
pub(super) fn opened_with(preferences: Preferences) -> App {
    let mut session = fixture_session(None);
    session.preferences = preferences;
    let mut app = headless_app_over(fixture_shelved_reader(), None, session);
    read_text(&mut app, "好");
    run_command(&mut app, "settings-open");
    settle(&mut app);
    run_command(&mut app, "tab-go 3");
    settle(&mut app);
    app
}

pub(super) fn shelf(app: &App) -> Vec<Shelved> {
    app.world()
        .resource::<Preferences>()
        .settings()
        .dictionaries
        .clone()
}

#[test]
fn it_lists_every_dictionary_and_holds_the_keys() {
    let mut app = opened();
    let frame = composed_frame(&app);
    let header = line_with(&frame, "名 稱");
    assert!(
        header.contains("類 別") && header.contains("狀 態"),
        "{frame}"
    );
    assert!(
        line_with(&frame, "[x] CC-CEDICT").contains("內 建"),
        "{frame}"
    );
    let added = line_with(&frame, "字 詞 小 典");
    assert!(
        added.contains("自 訂") && added.contains("已 安 裝"),
        "{frame}"
    );
    let offered = line_with(&frame, "國 語 辭 典 簡 編 本");
    assert!(
        offered.contains("教 育 部 國 語") && offered.contains(" MB"),
        "{frame}"
    );
    assert!(!frame.contains("可 下 載"), "{frame}");
    assert_eq!(holder(&mut app), Holder::Dictionaries);
}

#[test]
fn space_disables_the_dictionary_in_hand() {
    let mut app = opened();
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character(' '));
    settle(&mut app);

    assert_eq!(shelf(&app), [Shelved::cedict(true), added(false)]);
    assert!(composed_frame(&app).contains("[ ]"));
}

/// An app listing CC-CEDICT and a dictionary compiled with `credit` into a
/// directory of its own, with the list open.
fn opened_with_credit(credit: &str) -> App {
    let dir = crate::client::fixtures::temp_dir("dictionaries-credit");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let mut builder = crate::dictionary::Builder::new("credited");
    builder.credit(credit);
    let mut body = crate::dictionary::Body::new();
    body.line(0);
    body.push(crate::dictionary::RunKind::Plain, "sense");
    builder.push(["好"], None, body).expect("it fits");
    let compiled = builder.finish().expect("one entry").dictionary.compiled();
    std::fs::write(dir.join("credited.ldict"), compiled).expect("written");
    let mut settings = fixture_session(None).preferences.settings().clone();
    settings.dictionaries = vec![
        Shelved::cedict(true),
        Shelved {
            name: "credited".to_owned(),
            file: Some("credited.ldict".to_owned()),
            is_enabled: true,
            fetched: None,
        },
    ];
    let locale = crate::common::i18n::Locale::ZhHant;
    opened_with(Preferences::new(settings, None, dir, locale, None))
}

/// Under the list, the dictionary in hand says what it holds and where it
/// came from, read from its file's head, then its credit; CC-CEDICT says
/// the edition built in.
#[test]
fn the_dictionary_in_hand_is_detailed_under_the_list() {
    let mut app = opened_with_credit("Ministry of Education");
    let frame = composed_frame(&app);
    assert!(frame.contains("CC BY-SA 4.0"), "{frame}");
    assert!(!frame.contains("Ministry of Education"), "{frame}");

    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    let frame = composed_frame(&app);
    let counts = line_with(&frame, "1 條");
    assert!(
        counts.contains("1 KB") && counts.contains("自 行 匯 入"),
        "{frame}"
    );
    assert!(frame.contains("Ministry of Education"), "{frame}");
    assert!(!frame.contains("CC BY-SA 4.0"), "{frame}");
}

/// A move reaches the card at once: the reader was built with CC-CEDICT
/// first, and the card follows the list rather than the reader.
#[test]
fn moving_a_dictionary_up_puts_it_first_on_the_card() {
    let mut app = opened();
    press_key(&mut app, Key::ArrowDown);
    press_key_with(&mut app, Key::ArrowUp, KeyModifiers::none().with_alt(true));
    settle(&mut app);
    assert_eq!(shelf(&app), [added(true), Shelved::cedict(true)]);

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    settle(&mut app);
    let card = composed_frame(&app);
    assert!(card.contains("fine, said the added one"), "{card}");
}

#[test]
fn cedict_is_refused_removal_and_another_is_asked_about() {
    let mut app = opened();
    press_key(&mut app, character('x'));
    settle(&mut app);
    assert!(!is_asking(&app));
    assert_eq!(
        said(&app),
        Some(&*rust_i18n::t!("dictionaries.cedict-stays"))
    );

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('x'));
    settle(&mut app);
    assert!(is_asking(&app));
    settle(&mut app);
    let asked = composed_frame(&app);
    assert!(asked.contains("移 除 詞 典"), "{asked}");
    assert_eq!(shelf(&app).len(), 2, "nothing goes before it is confirmed");
}

#[test]
fn a_confirmed_removal_takes_it_off_the_list() {
    let mut app = opened();
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('x'));
    settle(&mut app);
    press_key(&mut app, Key::Tab);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert_eq!(shelf(&app), [Shelved::cedict(true)]);
    assert!(!shelf(&app).iter().any(|row| row.name == FIXTURE_ADDED));
    assert_ne!(CEDICT, FIXTURE_ADDED);
}

/// Asked over the list, the dialog covers it: none of the rows running
/// on under it show through, and answering it hands the list back the
/// keyboard.
#[test]
fn removing_asks_over_the_list() {
    let fillers = (0..LONG_SHELF).map(|at| Shelved {
        name: format!("{FILLER}{at}"),
        file: Some(format!("{FILLER}{at}.ldict")),
        is_enabled: true,
        fetched: None,
    });
    let shelf = [Shelved::cedict(true), added(true)]
        .into_iter()
        .chain(fillers)
        .collect();
    let mut app = opened_over(shelf);
    assert!(composed_frame(&app).contains(&format!("{FILLER}{}", LONG_SHELF / 4)));

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('x'));
    settle(&mut app);
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("移 除 詞 典"), "{frame}");
    let covered = inside_the_dialog(&mut app);
    assert!(!covered.contains(FILLER), "the list shows through: {frame}");
    assert_eq!(holder(&mut app), Holder::Confirm);

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert_eq!(holder(&mut app), Holder::Dictionaries);
}

/// A click outside closes the list, but not while a question stands over
/// it: the question is answered first.
#[test]
fn a_click_outside_closes_it_unless_a_question_stands() {
    let mut app = opened();
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, character('x'));
    settle(&mut app);

    click(&mut app, LAST_CELL.0, LAST_CELL.1);
    settle(&mut app);
    assert!(is_asking(&app));
    assert!(
        is_open::<DictionariesRoot>(&mut app),
        "it closed under the question"
    );

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    click(&mut app, LAST_CELL.0, LAST_CELL.1);
    settle(&mut app);
    assert!(!is_open::<DictionariesRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Reader);
}

/// `z` opens the overlay on this tab from the page, and puts the tab in
/// hand from the jobs; the palette's command does it from any tab.
#[test]
fn z_and_the_palette_open_the_dictionaries() {
    let mut app = headless_app_over(fixture_shelved_reader(), None, fixture_session(None));
    read_text(&mut app, "好");
    press_key(&mut app, character('z'));
    settle(&mut app);
    assert!(is_open::<DictionariesRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Dictionaries);

    run_command(&mut app, "tab-go 2");
    settle(&mut app);
    assert!(!is_open::<DictionariesRoot>(&mut app));
    press_key(&mut app, character('z'));
    settle(&mut app);
    assert!(is_open::<DictionariesRoot>(&mut app));

    run_command(&mut app, "tab-go 1");
    settle(&mut app);
    run_command(&mut app, "詞典");
    settle(&mut app);
    assert!(is_open::<DictionariesRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Dictionaries);
}

/// A download listed before rows recorded their fetch is named by the
/// fetch its name matches; anything else was imported.
#[test]
fn the_details_name_the_download_a_row_came_from() {
    use crate::client::fetch::Fetchable;
    let kangxi = Fetchable::Kangxi.dictionary_name().expect("it is one");
    let mut app = opened_over(vec![
        Shelved::cedict(true),
        Shelved {
            name: kangxi.to_owned(),
            file: Some("not-there.ldict".to_owned()),
            is_enabled: true,
            fetched: None,
        },
        added(true),
    ]);
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    assert!(composed_frame(&app).contains("kangxi"));
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(
        !frame.contains("kangxi") && frame.contains("自 行 匯 入"),
        "{frame}"
    );
}

/// On a small screen the list keeps four rows and the names of what it
/// lists, and the categories and the details give way.
#[test]
fn a_small_screen_keeps_the_names_in_the_list() {
    let mut app = opened();
    let category = "教 育 部 國 語";
    let frame = composed_frame(&app);
    assert!(
        frame.contains(category) && frame.contains("CC BY-SA"),
        "{frame}"
    );

    resize(&mut app, 40, 12);

    let frame = composed_frame(&app);
    for shown in [
        "CC-CEDICT",
        "字 詞 小 典",
        "國 語 辭 典 簡 編 本",
        "成 語 典",
    ] {
        assert!(frame.contains(shown), "{shown}: {frame}");
    }
    assert!(
        !frame.contains(category) && !frame.contains("CC BY-SA"),
        "{frame}"
    );
}

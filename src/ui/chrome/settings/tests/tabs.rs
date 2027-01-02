//! The overlay's tabs: switching, what each switch keeps, and the strip.

use unicode_width::UnicodeWidthStr;

use super::*;
use crate::ui::chrome::dictionaries::DictionariesList;
use crate::ui::chrome::settings::tabs::{Tab, TabOf};
use crate::ui::queue::board::JobsTable;
use crate::ui::test_harness::{headless_app, queue_text, symbol_at, voiced};

/// Which panels stand, as (jobs, settings, dictionaries).
fn standing(app: &mut App) -> (bool, bool, bool) {
    let world = app.world_mut();
    let jobs = world.query::<&JobsTable>().iter(world).next().is_some();
    let rows = world.query::<&Field>().iter(world).next().is_some();
    let listed = (world.query::<&DictionariesList>().iter(world).next()).is_some();
    (jobs, rows, listed)
}

/// Whether the jobs' table stands, and whether any settings row does.
fn panels(app: &mut App) -> (bool, bool) {
    let (jobs, rows, _) = standing(app);
    (jobs, rows)
}

/// Whether `tab`'s box is open at its foot onto the box below, as the
/// one in hand is: a closed one sits on the baseline.
fn is_open_tab(app: &mut App, tab: Tab) -> bool {
    let world = app.world_mut();
    let mut items = world.query::<(&TabOf, &ComputedWidgetArea)>();
    let area = (items.iter(world))
        .find(|(of, _)| of.0 == tab)
        .map(|(_, area)| area.0)
        .expect("the strip has the tab");
    symbol_at(app, area.x + 1, area.bottom() - 1) == " "
}

/// Whether `tab`'s box is drawn in the box's own colour, the theme's
/// focused border, as the one in hand is.
fn is_tinted(app: &mut App, tab: Tab) -> bool {
    let (x, y) = tab_at(app, tab);
    let tint = app.world().resource::<UiTheme>().focused.fg;
    composed_buffer(app)
        .cell((x - 1, y))
        .is_some_and(|corner| Some(corner.fg) == tint)
}

/// Where the strip draws `tab`.
fn tab_at(app: &mut App, tab: Tab) -> (u16, u16) {
    let world = app.world_mut();
    let mut items = world.query::<(&TabOf, &ComputedWidgetArea)>();
    let area = (items.iter(world))
        .find(|(of, _)| of.0 == tab)
        .map(|(_, area)| area.0)
        .expect("the strip has the tab");
    (area.x + 1, area.y)
}

/// `]` and `[` step through the tabs and wrap at either end, a digit
/// goes straight to its tab, and only the panel in hand stands.
#[test]
fn brackets_and_digits_switch_tabs_wrapping() {
    let mut app = settings_app(None);
    for (key, tab) in [
        (']', Tab::Jobs),
        (']', Tab::Dictionaries),
        (']', Tab::Sources),
        (']', Tab::About),
        (']', Tab::Settings),
        ('[', Tab::About),
        ('1', Tab::Settings),
        ('3', Tab::Dictionaries),
        ('4', Tab::Sources),
        ('5', Tab::About),
        ('2', Tab::Jobs),
        ('[', Tab::Settings),
    ] {
        press_key(&mut app, character(key));
        settle(&mut app);
        settle(&mut app);
        let shown = (
            tab == Tab::Jobs,
            tab == Tab::Settings,
            tab == Tab::Dictionaries,
        );
        assert_eq!(standing(&mut app), shown, "after {key}");
        let holding = match tab {
            Tab::Settings => Holder::Settings,
            Tab::Jobs => Holder::Jobs,
            Tab::Dictionaries => Holder::Dictionaries,
            Tab::Sources => Holder::Sources,
            Tab::About => Holder::About,
        };
        assert_eq!(holder(&mut app), holding, "after {key}");
        for other in Tab::ALL {
            assert_eq!(is_open_tab(&mut app, other), other == tab, "after {key}");
            assert_eq!(is_tinted(&mut app, other), other == tab, "after {key}");
        }
    }
}

/// A digit or a bracket typed into a path is part of the path, not a
/// tab: `kokoro-82m` would otherwise leave the row half typed.
#[test]
fn the_tab_keys_are_text_in_a_typed_row() {
    let dir = temp_dir("settings-tab-keys");
    let file = dir.join("config.toml");
    let mut app = settings_app(Some(file.clone()));
    go_to(&mut app, Field::Models);
    for key in ['1', '2', '[', ']'] {
        press_key(&mut app, character(key));
    }
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert_eq!(panels(&mut app), (false, true));
    let kept = read(&file).0.models.expect("written");
    assert!(kept.display().to_string().ends_with("12[]"), "{kept:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A click on a tab puts it in hand, its panel taking the keyboard, and
/// what was typed into a row is kept as leaving the row would keep it.
#[test]
fn a_click_on_a_tab_switches_and_keeps_what_was_typed() {
    let dir = temp_dir("settings-tab-click");
    let file = dir.join("config.toml");
    let mut app = settings_app(Some(file.clone()));
    go_to(&mut app, Field::Models);
    press_key(&mut app, character('9'));

    let (x, y) = tab_at(&mut app, Tab::Jobs);
    click(&mut app, x, y);
    settle(&mut app);
    settle(&mut app);

    assert_eq!(panels(&mut app), (true, false));
    assert_eq!(holder(&mut app), Holder::Jobs);
    let kept = read(&file).0.models.expect("written");
    assert!(kept.display().to_string().ends_with('9'), "{kept:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The overlay opens again on the tab last in hand.
#[test]
fn the_overlay_opens_on_the_tab_last_used() {
    let mut app = settings_app(None);
    press_key(&mut app, character(']'));
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert!(!is_open::<SettingsRoot>(&mut app));

    press_key(&mut app, character(','));
    settle(&mut app);
    settle(&mut app);
    assert_eq!(panels(&mut app), (true, false));
    let frame = composed_frame(&app);
    assert!(frame.contains("[/] 分 頁"), "{frame}");
}

/// The jobs' tab counts the work queued, and says so as it changes.
#[test]
fn the_jobs_tab_counts_what_is_queued() {
    let mut app = voiced(headless_app());
    press_key(&mut app, character(','));
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("任 務") && !frame.contains("任 務  (1)"),
        "{frame}"
    );
    press_key(&mut app, Key::Escape);

    queue_text(&mut app, "今天天氣很好。");
    press_key(&mut app, character(','));
    settle(&mut app);
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(frame.contains("任 務  (1)"), "{frame}");
}

/// The tab in hand is the box's colour while the keyboard is in the
/// overlay, and plain, as the box's border is, under the voices standing
/// over it.
#[test]
fn the_tab_in_hand_is_tinted_while_the_overlay_has_the_keyboard() {
    let mut app = settings_app(None);
    assert!(is_tinted(&mut app, Tab::Settings));

    go_to(&mut app, Field::Voice);
    press_key(&mut app, character(' '));
    settle(&mut app);
    settle(&mut app);
    assert_eq!(holder(&mut app), Holder::Voices);
    assert!(!is_tinted(&mut app, Tab::Settings));

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    settle(&mut app);
    assert_eq!(holder(&mut app), Holder::Settings);
    assert!(is_tinted(&mut app, Tab::Settings));
}

/// The About tab credits the dictionary built in, by the day it was
/// published and its licence, and scrolls to the last credit; Esc closes it.
#[test]
fn the_about_tab_credits_what_langdu_is_made_of() {
    let mut app = settings_app(None);
    press_key(&mut app, character('5'));
    settle(&mut app);
    settle(&mut app);

    let frame = composed_frame(&app);
    let date = crate::dictionary::built_in_cedict_date().expect("a date");
    let cedict = (frame.lines())
        .find(|row| row.contains("CC-CEDICT"))
        .unwrap_or_default();
    assert!(cedict.contains(&date), "{frame}");
    assert!(cedict.contains("CC BY-SA 4.0"), "{frame}");

    for _ in 0..15 {
        press_key(&mut app, Key::ArrowDown);
        settle(&mut app);
    }
    let frame = composed_frame(&app);
    assert!(frame.contains("CC BY-ND 3.0 TW"), "{frame}");
    assert!(frame.contains("其 他 詞 典"), "{frame}");

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert!(!is_open::<SettingsRoot>(&mut app));
}

/// The settings opened where the reader is drawn on `screen`.
fn opened_on(screen: Screen) -> App {
    let mut app = book_app(None, None);
    (app.world_mut().resource_mut::<Preferences>()).draw_on(screen);
    press_key(&mut app, character(','));
    settle(&mut app);
    app
}

/// Every screen has every tab, a page the dictionaries and the news too.
#[test]
fn each_screen_has_every_tab() {
    for screen in [Screen::Terminal, Screen::Window, Screen::Page] {
        let mut app = opened_on(screen);
        for (key, tab) in ('1'..).zip(Tab::ALL) {
            press_key(&mut app, character(key));
            settle(&mut app);
            settle(&mut app);
            assert!(is_tinted(&mut app, tab), "{key} on {screen:?}");
        }
    }
}

/// Each screen has the rows that set something on it: a face to pick only in
/// a window, and in a page no processor, translator or folder.
#[test]
fn each_screen_shows_the_rows_it_has() {
    let shown = |screen| {
        let mut app = opened_on(screen);
        let world = app.world_mut();
        let rows: Vec<Field> = world.query::<&Field>().iter(world).copied().collect();
        Field::ALL.map(|field| rows.contains(&field))
    };
    let without = |gone: &[Field]| Field::ALL.map(|field| !gone.contains(&field));

    assert_eq!(shown(Screen::Window), without(&[]));
    assert_eq!(shown(Screen::Terminal), without(&[Field::Face]));
    assert_eq!(
        shown(Screen::Page),
        without(&[
            Field::Face,
            Field::Cpu,
            Field::AutoTranslate,
            Field::Models,
            Field::Translator,
            Field::Dictionary,
        ])
    );
}

/// A page credits its one voice and its one face, and none of the rest.
#[test]
fn a_page_credits_only_what_it_has() {
    let of = |screen| crate::ui::chrome::about::credits("en", screen);
    let page = of(Screen::Page);
    let credits: Vec<&str> = page.iter().map(|(credit, _)| credit.as_ref()).collect();
    let said = credits.join("\n");

    assert!(
        ["PrimeTTS", "CC-CEDICT", "Sarasa"]
            .iter()
            .all(|has| said.contains(has)),
        "{said}"
    );
    assert!(
        !["Qwen3", "Kokoro", "WenKai"]
            .iter()
            .any(|not| said.contains(not)),
        "{said}"
    );
    assert!(page.len() < of(Screen::Terminal).len());
}

/// No credit is so long that its licence is cut off, in either language.
#[test]
fn every_credit_fits_its_row_with_its_licence() {
    /// The borders, the padding, the cursor, the scrollbar and one between.
    const AROUND: usize = 2 + 2 + 2 + 1 + 1;
    let room = usize::from(crate::ui::chrome::settings::OVERLAY_COLS) - AROUND;
    for locale in ["en", "zh-Hant"] {
        for (credit, licence) in crate::ui::chrome::about::credits(locale, Screen::Window) {
            let taken = credit.width() + licence.width();
            assert!(taken <= room, "{taken} of {room}: {credit} {licence}");
        }
    }
}

/// Where the names do not all fit, the tab in hand keeps its own and the
/// others say the number of the key that picks them, each a click away.
#[test]
fn a_narrow_strip_names_the_tab_in_hand() {
    let mut app = headless_app();
    run_command(&mut app, "settings-open");
    settle(&mut app);
    let strip = |app: &mut App| {
        let row = usize::from(tab_at(app, Tab::Settings).1) + 1;
        let frame = composed_frame(app);
        let row = frame.lines().nth(row).expect("the strip");
        row.replace([' ', '│'], "")
    };
    resize(&mut app, 40, 12);
    assert_eq!(strip(&mut app), "設定2345");

    for (tab, said) in [
        (Tab::Dictionaries, "12詞典45"),
        (Tab::About, "1234關於"),
        (Tab::Settings, "設定2345"),
    ] {
        let (x, y) = tab_at(&mut app, tab);
        click(&mut app, x, y + 1);
        settle(&mut app);
        settle(&mut app);
        assert_eq!(strip(&mut app), said);
        assert!(is_open_tab(&mut app, tab), "{tab:?}");
    }

    resize(&mut app, 80, 24);
    assert!(strip(&mut app).contains("設定任務"), "{}", strip(&mut app));
}

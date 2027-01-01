//! The ways in: the key that opens each, what each opens, and what is
//! kept once one is closed.

mod paste;

use bevy_app::App;
use bevy_ecs::prelude::{Component, With};
use bevy_input::keyboard::Key;
use bevy_input_focus::InputFocus;
use bevy_input_focus::tab_navigation::TabNavigationPlugin;
use plurimus::ratatui_core::layout::Rect;
use plurimus::terminal::TerminalSize;
use plurimus::ui::ComputedWidgetArea;
use plurimus::widgets::file_picker;

use super::{OpenDraft, OpenOverlay, PageField, PageOverlay, PasteOverlay, RecentOverlay};
use crate::client::settings::{Setting, Settings, ThemeName};
use crate::common::i18n::Locale;
use crate::common::keys::Holder;
use crate::test_process::in_own_process;
use crate::ui::book::fetch::{already, not_a_url};
use crate::ui::book::opened::Opened;
use crate::ui::chrome::settings::SettingsRoot;
use crate::ui::chrome::theme::Theme;
use crate::ui::queue::board::JobsRoot;
use crate::ui::queue::tasks::{Task, Tasks};
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    choose_file, clear_shelved, click_at, fixture_book, fixture_session, harness_dictionaries,
    has_quit, headless_app, headless_start_app, holder, is_open, is_opening, marked, open_overlay,
    open_paste, reading, run_command, said, settle, shelved_file, style_of_glyph, temp_dir, typed,
};
use crate::ui::test_harness::{fetching, jobs_screen};
use plurimus::testing::{character, composed_frame, press_key, send_paste};
use rust_i18n::t;

/// Where the part marked `M` is drawn.
fn area_of<M: Component>(app: &mut App) -> Rect {
    let world = app.world_mut();
    let mut parts = world.query_filtered::<&ComputedWidgetArea, With<M>>();
    parts.single(world).expect("the part is spawned").0
}

/// Opens the box a page's address is typed into, by its key.
fn open_page(app: &mut App) {
    press_key(app, character('u'));
    settle(app);
}

/// Each way in is a key of its own and a box of its own, titled for what
/// it opens, with nothing of the key typed into it, and Esc closes it.
#[test]
fn each_way_in_opens_its_own_box_and_esc_closes_it() {
    let mut app = headless_app();
    let ways: [(char, &str, fn(&mut App) -> bool); 4] = [
        ('o', "開 啟 檔 案", is_open::<OpenOverlay>),
        ('u', "開 啟 網 頁", is_open::<PageOverlay>),
        ('P', "貼 上 文 字", is_open::<PasteOverlay>),
        ('r', "讀 過 的 書", is_open::<RecentOverlay>),
    ];
    for (key, title, is_standing) in ways {
        press_key(&mut app, character(key));
        settle(&mut app);
        assert!(is_standing(&mut app), "{key} opened nothing");
        let frame = composed_frame(&app);
        assert!(frame.contains(title), "{key}: {frame}");
        match key {
            'o' => assert_eq!(typed::<file_picker::Field>(&mut app), "", "o was typed"),
            'u' => assert_eq!(typed::<PageField>(&mut app), "", "u was typed"),
            _ => {}
        }

        press_key(&mut app, Key::Escape);
        settle(&mut app);
        assert!(!is_standing(&mut app), "Esc left {key}'s box");
        assert_eq!(holder(&mut app), Holder::Reader);
    }
    assert!(
        app.world().resource::<OpenDraft>().0.is_empty(),
        "P was typed"
    );
}

/// A way in is a step away from the jobs too, and closing it hands the
/// keys back to them.
#[test]
fn o_opens_the_picker_over_the_jobs_and_esc_returns_there() {
    let mut app = headless_app();
    jobs_screen(&mut app);
    open_overlay(&mut app);

    assert!(is_opening(&mut app));
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!is_opening(&mut app));
    assert!(is_open::<JobsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Jobs);
}

/// Tab is answered by what asks for it alone: the plugin answering it on
/// the window would find no tab stop on the page, and log a warning for
/// every press there.
///
/// A guard on the plugin staying out rather than a reading of the log,
/// since without it nothing can write that warning. That a press moves
/// nothing outside a form is `tab_moves_nothing_outside_a_form`'s.
#[test]
fn tab_is_answered_where_it_is_asked_for_alone() {
    let app = headless_app();

    assert!(!app.is_plugin_added::<TabNavigationPlugin>());
}

/// The fields are their boxes', so a letter typed into either is text
/// rather than a reader's key.
#[test]
fn a_letter_typed_into_the_file_or_page_field_is_text() {
    let mut app = headless_app();
    open_overlay(&mut app);
    press_key(&mut app, character('q'));
    assert_eq!(typed::<file_picker::Field>(&mut app), "q");
    press_key(&mut app, Key::Escape);
    open_page(&mut app);
    press_key(&mut app, character(','));

    assert!(!has_quit(&app), "q quit");
    assert!(!is_open::<SettingsRoot>(&mut app), ", opened the settings");
    assert_eq!(typed::<PageField>(&mut app), ",");
}

#[test]
fn a_file_chosen_in_the_picker_opens_and_closes_the_overlay() {
    let book = shelved_file("picked", "短文.txt", "今天天氣很好。".as_bytes());
    let mut app = headless_app();

    choose_file(&mut app, &book);

    assert_eq!(reading(&app).document().text(), "今天天氣很好。");
    assert!(!is_opening(&mut app), "the overlay stayed");
    assert_eq!(
        app.world().resource::<Opened>().source(),
        Some(book.as_path())
    );
    clear_shelved(&book);
}

#[test]
fn a_file_that_will_not_open_says_why_and_stays() {
    let book = shelved_file("unreadable", "壞.txt", &[0xff, 0xfe, 0x00]);
    let mut app = headless_app();

    choose_file(&mut app, &book);

    assert!(is_opening(&mut app));
    let told = said(&app).unwrap_or_default();
    assert!(told.contains("壞.txt"), "{told}");
    clear_shelved(&book);
}

/// The field is `url-open` with its address typed in: what it refuses is
/// what the command refuses, and a page while one is fetched is refused
/// as the command refuses it.
#[test]
fn the_page_field_opens_through_the_fetch() {
    let mut app = headless_app();
    open_page(&mut app);
    send_paste(&mut app, "books/三國演義.epub");
    press_key(&mut app, Key::Enter);
    assert_eq!(said(&app), Some(not_a_url().as_str()));
    assert!(is_open::<PageOverlay>(&mut app), "a refused page closed it");

    let mut app = headless_app();
    let _says = fetching(&mut app, "https://news.example/other");
    open_page(&mut app);
    send_paste(&mut app, "https://news.example/typhoon");
    press_key(&mut app, Key::Enter);
    assert_eq!(said(&app), Some(already().as_str()));
    assert!(is_open::<PageOverlay>(&mut app), "a refused page closed it");
}

/// An address taken closes the box at once: the fetch is a row on the
/// jobs from there, and its page opens when it lands. The address names
/// no host, so it fails before anything is asked of anybody.
#[test]
fn an_address_taken_closes_the_box_and_lists_the_fetch() {
    let mut app = headless_app();
    open_page(&mut app);
    send_paste(&mut app, NOBODY);
    press_key(&mut app, Key::Enter);

    assert!(
        !is_open::<PageOverlay>(&mut app),
        "the box stayed over the fetch"
    );
    let listed = app
        .world()
        .resource::<Tasks>()
        .rows()
        .next()
        .map(Task::cells);
    assert_eq!(
        listed.as_ref().map(|cells| &cells[..2]),
        Some(&[NOBODY.to_owned(), t!("jobs.kind.fetch").into_owned()][..])
    );
}

/// An address naming no host, which no connection is made for.
const NOBODY: &str = "https:///page";

/// A click on the field gives it the keyboard back.
#[test]
fn a_click_on_the_field_gives_it_the_keyboard() {
    let mut app = headless_app();
    open_page(&mut app);
    app.world_mut().resource_mut::<InputFocus>().clear();

    let field = area_of::<PageField>(&mut app);
    click_at(&mut app, field.x + 1, field.y);
    assert_eq!(holder(&mut app), Holder::Choosing);
    press_key(&mut app, character('q'));
    assert!(!has_quit(&app), "the q quit");
    assert_eq!(typed::<PageField>(&mut app), "q");
}

/// With no book there is nothing to do but open one, so the session
/// starts on the picker over the welcome; given a book, on the book.
#[test]
fn the_picker_opens_at_start_only_without_a_book() {
    let mut app = headless_start_app(None, fixture_session(None));
    settle(&mut app);
    assert!(is_opening(&mut app));
    assert_eq!(holder(&mut app), Holder::Choosing);

    let book = Some(fixture_book(&["今天天氣很好。"]));
    let mut app = headless_start_app(book, fixture_session(None));
    settle(&mut app);
    assert!(!is_opening(&mut app));
}

/// A session given no book that has read one before starts on the books
/// read before, since going back to one is the likeliest thing to want.
#[test]
fn the_books_read_before_open_at_start_where_there_are_any() {
    let positions = temp_dir("start-recent-positions");
    std::fs::create_dir_all(&positions).expect("a temporary directory");
    std::fs::write(
        positions.join("0123456789abcdef"),
        "0 0\n/books/後來.txt\n後來\n",
    )
    .expect("a bookmark");
    let mut app = headless_start_app(None, fixture_session(Some(positions.clone())));
    settle(&mut app);

    assert!(is_open::<RecentOverlay>(&mut app));
    assert!(!is_opening(&mut app));
    assert_eq!(holder(&mut app), Holder::Recent);
    let _ = std::fs::remove_dir_all(positions);
}

/// The picker a session starts on is drawn in the theme the settings
/// name, not the one in force before they were read: it sets the books it
/// lists apart in that theme's style, and in a theme's put on while it is
/// open. With no book read before it opens
/// where the reader was started, so the test starts in a directory of its
/// own, in a process of its own.
#[test]
fn the_picker_at_start_wears_the_theme_named() {
    in_own_process(
        "ui::chrome::open::tests::the_picker_at_start_wears_the_theme_named",
        picker_at_start_wears_the_theme_named,
    );
}

fn picker_at_start_wears_the_theme_named() {
    let book = shelved_file("start-theme", "短文.txt", "你好。".as_bytes());
    std::fs::write(book.with_file_name("長文.txt"), "你好。").expect("a second book");
    let dir = book.parent().expect("the book's directory").to_owned();
    std::env::set_current_dir(&dir).expect("the books' directory");
    let mut session = fixture_session(None);
    let settings = Settings {
        theme: ThemeName::Light,
        ..crate::ui::test_harness::fixture_settings()
    };
    session.preferences =
        Preferences::new(settings, None, harness_dictionaries(), Locale::ZhHant, None);

    let mut app = headless_start_app(None, session);
    settle(&mut app);
    settle(&mut app);
    assert!(is_opening(&mut app), "the picker did not open at start");

    let worn = app.world().resource::<Theme>().openable;
    assert_ne!(
        worn,
        Theme::default().openable,
        "the theme named is the default"
    );
    // Two books, so one of them is not the row under the cursor, which is
    // drawn in a style of its own.
    for glyph in ["短", "長"] {
        let drawn = style_of_glyph(&app, glyph).expect("the picker lists the book");
        assert_eq!(drawn.fg, worn.fg, "{glyph}");
    }

    // A theme put on while it is open sets them apart in its own style.
    let mut preferences = app.world_mut().resource_mut::<Preferences>();
    preferences
        .change(&Setting::Theme(ThemeName::Dark))
        .expect("kept");
    settle(&mut app);
    settle(&mut app);
    let worn = app.world().resource::<Theme>().openable;
    assert_eq!(worn, Theme::default().openable);
    for glyph in ["短", "長"] {
        let drawn = style_of_glyph(&app, glyph).expect("the picker lists the book");
        assert_eq!(drawn.fg, worn.fg, "{glyph} kept the theme it opened in");
    }
    clear_shelved(&book);
}

/// The box is laid out again in the body a resize leaves: its own size
/// where that fits, cut to the body where it does not, centred either way.
#[test]
fn the_overlay_follows_a_resize() {
    let mut app = headless_app();
    open_overlay(&mut app);
    assert_eq!(marked::<OpenOverlay>(&app), Rect::new(4, 1, 72, 20));

    app.insert_resource(TerminalSize::new(120, 40));
    settle(&mut app);
    settle(&mut app);

    assert_eq!(marked::<OpenOverlay>(&app), Rect::new(24, 9, 72, 20));
}

/// What was typed is kept while the box is closed, which is what
/// lets a reader look something up and come back to what they were
/// part way through typing.
#[test]
fn what_was_typed_survives_a_look_at_the_jobs_and_settings() {
    let mut app = headless_app();
    open_paste(&mut app);
    send_paste(&mut app, "今天天氣很好。");
    press_key(&mut app, Key::Escape);

    jobs_screen(&mut app);
    press_key(&mut app, Key::Escape);
    run_command(&mut app, "settings-open");
    settle(&mut app);
    press_key(&mut app, Key::Escape);
    open_paste(&mut app);
    settle(&mut app);

    assert!(composed_frame(&app).contains("今 天 天 氣 很 好"));
}

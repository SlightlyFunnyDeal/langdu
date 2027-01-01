use std::path::PathBuf;

use crate::client::settings::{CardReading, Language, Settings, ThemeName, read};
use crate::common::i18n::Locale;
use bevy_app::App;
use bevy_ecs::prelude::With;
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::style::Color;
use plurimus::render::{FrameBuffer, TerminalRenderApp};
use plurimus::text::TextInput;
use plurimus::ui::ComputedWidgetArea;
use plurimus::ui::style::UiTheme;

use super::{Field, Form};
use crate::test_process::in_own_process;
use crate::ui::app::Session;
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::settings::SettingsRoot;
use crate::ui::chrome::theme::{Palette, Theme};
use crate::ui::queue::queueing::AutoQueue;
use crate::ui::settings::{Preferences, Screen};
use crate::ui::test_harness::{
    fixture_book, fixture_session, fixture_settings, harness_dictionaries, headless_session_app,
    holder, is_open, is_opening, run_command, said, settle, temp_dir,
};
use plurimus::input::KeyModifiers;
use plurimus::testing::{
    character, click, composed_frame, press_at, press_key, press_key_with, release_at,
};

/// An app whose settings are kept in `file`, the Settings open the way a
/// reader opens them.
fn settings_app(file: Option<PathBuf>) -> App {
    let mut app = book_app(file, None);
    press_key(&mut app, character(','));
    settle(&mut app);
    app
}

/// The same, reading `book`, and the Settings not yet open.
fn book_app(file: Option<PathBuf>, book: Option<crate::reader::Book>) -> App {
    book_app_with(fixture_settings(), file, book)
}

/// The same, the session's settings `settings`.
fn book_app_with(
    settings: Settings,
    file: Option<PathBuf>,
    book: Option<crate::reader::Book>,
) -> App {
    let session = Session {
        preferences: Preferences::new(settings, file, harness_dictionaries(), Locale::ZhHant, None),
        ..fixture_session(None)
    };
    headless_session_app(book, session)
}

fn settings(app: &App) -> &Settings {
    app.world().resource::<Preferences>().settings()
}

fn at(app: &App) -> Field {
    app.world().resource::<Form>().at
}

/// Moves the form to `field` with ↓ or ↑, as a reader would.
pub(super) fn go_to(app: &mut App, field: Field) {
    let place = |field: Field| Field::ALL.iter().position(|at| *at == field);
    for _ in 0..Field::ALL.len() {
        let now = at(app);
        if now == field {
            break;
        }
        let key = if place(now) < place(field) {
            Key::ArrowDown
        } else {
            Key::ArrowUp
        };
        press_key(app, key);
    }
    settle(app);
    assert_eq!(at(app), field);
}

/// `,` opens the overlay, named by its first tab, and every row is there
/// with what it sets: those past the box's foot once the cursor goes down
/// to them.
#[test]
fn the_settings_overlay_lists_every_setting() {
    let mut app = settings_app(None);
    assert!(is_open::<SettingsRoot>(&mut app));
    assert_eq!(holder(&mut app), Holder::Settings);

    let frame = composed_frame(&app);
    assert!(
        frame.contains("│ 設 定  │"),
        "the first tab names it: {frame}"
    );
    assert!(
        frame.contains("╭╯      ╰┴"),
        "it stands open on the box: {frame}"
    );
    for row in ["語 言", "外 觀", "聲 音", "自 動 排 程", "插 圖"] {
        assert!(frame.contains(row), "{row}: {frame}");
    }
    assert!(frame.contains("› 語 言"), "{frame}");
    assert!(frame.contains("(•) 自 動"), "{frame}");
    assert!(frame.contains("Qwen3 · vivian ›"), "{frame}");
    assert!(frame.contains("[x] 朗 讀 時 排 入 下 一 章"), "{frame}");
    assert!(frame.contains("↑↓ 欄 位"), "{frame}");
    assert!(frame.contains('▼'), "nothing says more is below: {frame}");

    go_to(&mut app, Field::Dictionary);
    let frame = composed_frame(&app);
    assert!(!frame.contains('▼'), "{frame}");
    assert!(frame.contains("翻 譯"), "{frame}");
    assert!(frame.contains("› 字 典"), "{frame}");
    assert!(frame.contains("[keys]"), "{frame}");
}

/// A config path too long for its row keeps both its ends, so the file's
/// name and the `[keys]` after it are still read.
#[test]
fn a_long_config_path_keeps_both_its_ends() {
    let file = PathBuf::from(
        "/home/a-reader/.config/langdu/some/deeply/nested/folder/of/settings/config.toml",
    );
    let mut app = settings_app(Some(file));
    go_to(&mut app, Field::Dictionary);

    let frame = composed_frame(&app);
    assert!(frame.contains("/home/"), "{frame}");
    assert!(frame.contains("config.toml"), "{frame}");
    assert!(frame.contains('…'), "{frame}");
    assert!(frame.contains("[keys]"), "{frame}");
}

/// The rows are the form's: ↓ moves to the next row without the press
/// changing a choice on either, which a stock radio group would.
#[test]
fn the_arrows_move_between_rows_and_change_nothing() {
    let mut app = settings_app(None);
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);

    assert_eq!(at(&app), Field::Theme);
    assert_eq!(settings(&app), &fixture_settings());
    assert!(composed_frame(&app).contains("› 外 觀"));

    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, Key::ArrowUp);
    assert_eq!(at(&app), Field::Language);
    assert_eq!(settings(&app), &fixture_settings());
}

/// Picking a theme restyles the reader and the stock widgets at once, and
/// a theme with a ground of its own paints the whole frame in it.
#[test]
fn a_theme_picked_is_worn_at_once() {
    let mut app = settings_app(None);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);

    // Light, since the reader opens dark: a theme not worn would show.
    assert_eq!(settings(&app).theme, ThemeName::Light);
    let light = Palette::named(ThemeName::Light, None);
    assert_eq!(*app.world().resource::<Theme>(), light.theme());
    let stock = app.world().resource::<UiTheme>();
    assert_eq!(stock.focused, light.ui_theme().focused);
    let ground = light.ground.expect("light has a ground");
    let frame = &app
        .sub_app(TerminalRenderApp)
        .world()
        .resource::<FrameBuffer>()
        .0;
    assert!(frame.content.iter().all(|cell| cell.bg != Color::Reset));
    assert_eq!(frame.content[frame.content.len() - 1].bg, ground.bg);

    press_key(&mut app, Key::ArrowRight);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    assert_eq!(settings(&app).theme, ThemeName::Auto);
    assert_eq!(*app.world().resource::<Theme>(), Theme::new());
}

/// Each change is kept in the file as it is made, which is made where
/// there was none.
#[test]
fn every_change_is_written_back_to_the_file() {
    let dir = temp_dir("settings-tab");
    let file = dir.join("langdu").join("config.toml");
    let mut app = settings_app(Some(file.clone()));

    go_to(&mut app, Field::Theme);
    press_key(&mut app, Key::ArrowRight);
    go_to(&mut app, Field::CardReading);
    press_key(&mut app, Key::ArrowRight);
    for field in [
        Field::Tones,
        Field::Pinyin,
        Field::Pictures,
        Field::PicturePause,
        Field::AutoQueue,
        Field::AutoTranslate,
        Field::Touch,
        Field::Cpu,
    ] {
        go_to(&mut app, field);
        press_key(&mut app, character(' '));
    }
    settle(&mut app);

    let (kept, unread) = read(&file);
    assert_eq!(unread, []);
    assert_eq!(kept.theme, ThemeName::Light);
    assert_eq!(kept.card_reading, CardReading::Zhuyin);
    assert_eq!(settings(&app).card_reading, CardReading::Zhuyin);
    assert!(kept.cpu);
    assert!(!kept.auto_queue);
    assert!(kept.auto_translate);
    assert!(kept.touch);
    assert!(!kept.pictures);
    assert!(!kept.picture_pause);
    assert!(kept.tones && kept.pinyin, "a reading aid was not written");
    assert!(
        settings(&app).tones && settings(&app).pinyin,
        "the session did not take them"
    );
    assert!(settings(&app).touch, "the session did not take it");
    assert!(settings(&app).auto_translate, "the session did not take it");
    assert!(!settings(&app).pictures, "the session did not take it");
    assert!(!app.world().resource::<AutoQueue>().is_on());
    let _ = std::fs::remove_dir_all(dir);
}

/// What is only read as the reader starts says so when it is changed, and
/// a typed row is kept when Enter is pressed in it.
#[test]
fn a_path_change_says_it_waits_for_the_next_start() {
    let dir = temp_dir("settings-path");
    let file = dir.join("config.toml");
    let mut app = settings_app(Some(file.clone()));
    go_to(&mut app, Field::Translator);
    assert_eq!(holder(&mut app), Holder::Settings);
    press_key(&mut app, character('5'));
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert_eq!(said(&app), Some(&*rust_i18n::t!("settings.next-start")));
    let (kept, _) = read(&file);
    assert!(kept.translator.display().to_string().ends_with('5'));
    let _ = std::fs::remove_dir_all(dir);
}

/// A letter that opens something from the page is text in a typed row:
/// `o` there is part of a path, not a way into Open.
#[test]
fn o_typed_into_a_row_is_text() {
    let mut app = settings_app(None);
    go_to(&mut app, Field::Dictionary);
    press_key(&mut app, character('o'));
    settle(&mut app);

    assert!(!is_opening(&mut app));
    assert_eq!(holder(&mut app), Holder::Settings);
}

/// What was typed into a row is kept when the overlay is closed by Esc,
/// not only by Enter or an arrow.
#[test]
fn what_is_typed_is_kept_when_the_overlay_is_closed() {
    let dir = temp_dir("settings-left");
    let file = dir.join("config.toml");
    let mut app = settings_app(Some(file.clone()));
    go_to(&mut app, Field::Dictionary);
    press_key(&mut app, character('7'));
    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!is_open::<SettingsRoot>(&mut app));
    let kept = read(&file).0.dictionary.expect("written");
    assert!(kept.display().to_string().ends_with('7'), "{kept:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Picking English says everything in English at once: the form and its
/// title, the hints, a list left open, and the overlays opened after. In a process of its own, since the locale is one
/// for the whole process.
#[test]
fn a_language_picked_is_spoken_everywhere_at_once() {
    in_own_process(
        "ui::chrome::settings::tests::a_language_picked_is_spoken_everywhere_at_once",
        || {
            let mut app = book_app(None, Some(fixture_book(&["今天天氣很好。", "你好。"])));
            press_key(&mut app, character('t'));
            run_command(&mut app, "settings-open");
            settle(&mut app);
            press_key(&mut app, Key::ArrowRight);
            settle(&mut app);
            assert_eq!(settings(&app).language, Language::En);

            let frame = composed_frame(&app);
            for said in ["Settings", "Sources", "Language", "Auto", "field"] {
                assert!(frame.contains(said), "{said}: {frame}");
            }
            assert!(!frame.contains("語 言"), "{frame}");

            press_key(&mut app, Key::Escape);
            settle(&mut app);
            let reading = composed_frame(&app);
            assert!(reading.contains("Contents"), "{reading}");
            assert!(reading.contains("Page 1/1"), "{reading}");
            let overlays = [
                ("palette-open", "Commands"),
                ("help-open", "Help"),
                ("messages-open", "Messages"),
            ];
            for (line, said) in overlays {
                run_command(&mut app, line);
                settle(&mut app);
                let over = composed_frame(&app);
                assert!(over.contains(said), "{said}: {over}");
                press_key(&mut app, Key::Escape);
                settle(&mut app);
            }
            press_key(&mut app, character('t'));
            press_key(&mut app, character('o'));
            settle(&mut app);
            let open = composed_frame(&app);
            assert!(open.contains("Open a file"), "{open}");
            assert!(open.contains("File"), "{open}");
            press_key(&mut app, Key::Escape);
            press_key(&mut app, character(','));
            press_key(&mut app, character(']'));
            settle(&mut app);
            let jobs = composed_frame(&app);
            assert!(jobs.contains("Chapter"), "{jobs}");
            assert!(jobs.contains("No jobs"), "{jobs}");
        },
    );
}

/// A key the file gives a command is the one that runs it, and an entry
/// that names nothing is told as the session opens.
#[test]
fn a_key_given_in_the_file_is_the_one_that_works() {
    let settings = Settings {
        keys: vec![
            ("settings-open".to_owned(), vec!["Z".to_owned()]),
            ("fly-away".to_owned(), vec!["f".to_owned()]),
        ],
        ..crate::ui::test_harness::fixture_settings()
    };
    let session = Session {
        preferences: Preferences::new(settings, None, harness_dictionaries(), Locale::ZhHant, None),
        ..fixture_session(None)
    };
    let mut app = headless_session_app(None, session);
    let journal = (app.world().resource::<crate::ui::chrome::toast::Toasts>()).journal();
    let told = journal.iter().filter(|said| said.text.contains("fly-away"));
    assert_eq!(told.count(), 1, "{journal:?}");

    press_key(&mut app, character(','));
    assert!(!is_open::<SettingsRoot>(&mut app));
    press_key(&mut app, character('Z'));
    assert!(is_open::<SettingsRoot>(&mut app));
}

/// Tab and Shift+Tab step through the rows as ↓ and ↑ do, and `,` opens
/// the form with nothing typed into it.
#[test]
fn tab_steps_through_the_rows_and_shift_tab_back() {
    let mut app = settings_app(None);
    assert_eq!(at(&app), Field::Language);

    press_key(&mut app, Key::Tab);
    press_key(&mut app, Key::Tab);
    assert_eq!(at(&app), Field::Tones);
    press_key_with(&mut app, Key::Tab, KeyModifiers::none().with_shift(true));
    assert_eq!(at(&app), Field::Theme);
    assert!(is_open::<SettingsRoot>(&mut app), "Tab left the settings");
    assert_eq!(settings(&app), &fixture_settings(), "the , was typed");
}

/// The speed is one value its arrows step: ←→ on its row, or a click on
/// either arrow, held at either end, played from the next sentence and
/// written back without waiting for the next start.
#[test]
fn the_speed_row_steps_with_the_arrows_and_a_click() {
    let dir = temp_dir("settings-speed");
    let file = dir.join("config.toml");
    let mut app = settings_app(Some(file.clone()));
    let speed = |factor| crate::client::settings::Speed::of(factor).expect("a step");
    go_to(&mut app, Field::Speed);
    assert!(
        composed_frame(&app).contains("‹  1×   ›"),
        "{}",
        composed_frame(&app)
    );

    press_key(&mut app, Key::ArrowRight);
    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    assert_eq!(settings(&app).speed, speed(1.5));
    assert!(
        composed_frame(&app).contains("‹ 1.5×  ›"),
        "{}",
        composed_frame(&app)
    );
    assert_ne!(said(&app), Some(&*rust_i18n::t!("settings.next-start")));
    for _ in 0..5 {
        press_key(&mut app, Key::ArrowLeft);
    }
    assert_eq!(settings(&app).speed, speed(0.5), "it wrapped round");

    let frame = composed_frame(&app);
    let (y, row) = (frame.lines().enumerate())
        .find(|(_, row)| row.contains("0.5×"))
        .expect("the speed's row");
    let x = row[..row.rfind('›').expect("its faster arrow")]
        .chars()
        .count();
    click(&mut app, x as u16, y as u16);
    settle(&mut app);
    assert_eq!(settings(&app).speed, speed(0.75));
    assert_eq!(read(&file).0.speed, speed(0.75));
    let _ = std::fs::remove_dir_all(dir);
}

mod clicks;
mod groups;
mod tabs;

/// The terminal draws in its own face, so its Settings offer no font.
#[test]
fn the_terminal_offers_no_font() {
    let app = settings_app(None);
    // A wide character is followed by the cell it covers.
    let frame = composed_frame(&app).replace(' ', "");

    assert!(!frame.contains(&*rust_i18n::t!("settings.face")), "{frame}");
}

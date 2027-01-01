//! The rows' headings, the models row, and the lines scrolling to keep
//! the row in hand in view.

use bevy_input::keyboard::Key;

use super::{at, book_app_with, go_to, settings_app};
use crate::client::settings::{Settings, read};
use crate::test_process::in_own_process;
use crate::ui::chrome::settings::Field;
use crate::ui::test_harness::{settle, temp_dir};
use plurimus::testing::{character, composed_frame, press_key};

/// The rows stand under their headings, in order, and the cursor passes a
/// heading by: ↓ from the last reading aid lands on the voice.
#[test]
fn the_rows_stand_under_headings_the_cursor_passes_over() {
    let mut app = settings_app(None);
    let in_order = |app: &bevy_app::App, order: &[&str]| {
        let frame = composed_frame(app);
        let places: Vec<usize> = (order.iter())
            .map(|said| (frame.find(said)).unwrap_or_else(|| panic!("{said}: {frame}")))
            .collect();
        assert!(
            places.windows(2).all(|pair| pair[0] < pair[1]),
            "out of order: {frame}"
        );
    };
    in_order(&app, &["閱 讀", "聲 調", "插 圖", "聲 音 ", "自 動 排 程"]);

    go_to(&mut app, Field::Touch);
    in_order(&app, &["聲 音 ", "自 動 排 程", "自 動 翻 譯", "裝 置"]);

    go_to(&mut app, Field::Models);
    in_order(&app, &["裝 置", "CPU", "檔 案", "模 型"]);
    let frame = composed_frame(&app);
    assert!(frame.contains("檔 案   下 次 啟 動 時 生 效"), "{frame}");

    // The touch row says 字典 too, so the dictionary is found by the cursor.
    go_to(&mut app, Field::Dictionary);
    in_order(&app, &["模 型", "› 字 典", "[keys]"]);

    go_to(&mut app, Field::PicturePause);
    press_key(&mut app, Key::ArrowDown);
    assert_eq!(at(&app), Field::Voice, "the heading was stopped on");
}

/// The models row shows the voice's own folder while none is set, which
/// passing the row by leaves unwritten, and writes `paths.models` when
/// something is typed into it.
#[test]
fn the_models_row_writes_only_what_is_typed() {
    let dir = temp_dir("settings-models");
    let file = dir.join("config.toml");
    let mut app = settings_app(Some(file.clone()));
    go_to(&mut app, Field::Models);
    assert!(composed_frame(&app).contains("models/qwen3-tts-0.6b"));
    press_key(&mut app, Key::ArrowDown);
    settle(&mut app);
    assert_eq!(read(&file).0.models, None, "passing the row wrote it");

    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, character('9'));
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    let kept = read(&file).0.models.expect("written");
    assert!(
        kept.display().to_string().ends_with('9'),
        "{}",
        kept.display()
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// Where the box is too short for every line, as in the touch layout's
/// shorter page, the lines scroll to keep the row in hand in view, its
/// heading with it, and the last row shows the note under it.
#[test]
fn the_rows_scroll_to_keep_the_row_in_hand_in_view() {
    let touch = Settings {
        touch: true,
        ..crate::ui::test_harness::fixture_settings()
    };
    let mut app = book_app_with(touch, None, None);
    press_key(&mut app, character(','));
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("閱 讀") && !frame.contains("[keys]"),
        "{frame}"
    );

    go_to(&mut app, Field::Dictionary);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("[keys]") && !frame.contains("閱 讀"),
        "{frame}"
    );

    for _ in 0..Field::ALL.len() {
        press_key(&mut app, Key::ArrowUp);
    }
    settle(&mut app);
    assert_eq!(at(&app), Field::Language);
    assert!(
        composed_frame(&app).contains("閱 讀"),
        "the heading stayed hidden"
    );
}

/// The dictionary row is empty while the one built in is read, which
/// passing the row by leaves unwritten; a file typed in is kept, and
/// emptying the row again is the one built in.
#[test]
fn the_dictionary_row_is_empty_until_a_file_is_named() {
    let dictionary_row = |app: &mut bevy_app::App| {
        let world = app.world_mut();
        let mut rows = world.query::<(&Field, &plurimus::text::TextInput)>();
        (rows.iter(world))
            .find(|(field, _)| **field == Field::Dictionary)
            .map(|(_, input)| input.value().to_owned())
            .expect("the dictionary row")
    };
    let dir = temp_dir("settings-dictionary");
    let file = dir.join("config.toml");
    let mut app = settings_app(Some(file.clone()));
    go_to(&mut app, Field::Dictionary);
    assert_eq!(dictionary_row(&mut app), "");
    press_key(&mut app, Key::ArrowUp);
    settle(&mut app);
    assert_eq!(read(&file).0.dictionary, None, "passing the row wrote it");

    go_to(&mut app, Field::Dictionary);
    press_key(&mut app, character('x'));
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    let named = read(&file).0.dictionary.expect("written");
    assert!(named.ends_with("x"), "{}", named.display());

    go_to(&mut app, Field::Dictionary);
    press_key(&mut app, Key::Backspace);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert_eq!(
        read(&file).0.dictionary,
        None,
        "{}",
        dictionary_row(&mut app)
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// The longest labels leave a gap before what they are set to, and the
/// longest boxes end before the scrollbar, in English, whose words are the
/// longer. In a process of its own, since the locale is one for the whole
/// process.
#[test]
fn the_longest_rows_are_whole_in_english() {
    in_own_process(
        "ui::chrome::settings::tests::groups::the_longest_rows_are_whole_in_english",
        || {
            let mut app = settings_app(None);
            press_key(&mut app, Key::ArrowRight);
            for (field, row) in [
                (Field::CardReading, "Card reading  ( ) None"),
                (
                    Field::PicturePause,
                    "Picture pause [x] While reading, rest on picture-only pages ",
                ),
                (
                    Field::Cpu,
                    "CPU           [ ] Voice and translator on CPU (next start) ",
                ),
            ] {
                go_to(&mut app, field);
                let frame = composed_frame(&app);
                assert!(frame.contains(row), "{row}: {frame}");
            }
        },
    );
}

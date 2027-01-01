//! A step slower or faster: kept in the file, said, and refused past
//! either end.

use crate::client::settings::{Speed, read};
use crate::common::i18n::Locale;
use bevy_app::App;

use crate::ui::app::Session;
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    fixture_session, harness_dictionaries, headless_session_app, said, temp_dir,
};
use plurimus::testing::{character, press_key};

/// A reader whose settings are kept in `file`.
fn reader_keeping(file: std::path::PathBuf) -> App {
    let session = Session {
        preferences: Preferences::new(
            crate::ui::test_harness::fixture_settings(),
            Some(file),
            harness_dictionaries(),
            Locale::ZhHant,
            None,
        ),
        ..fixture_session(None)
    };
    headless_session_app(None, session)
}

fn speed(app: &App) -> Speed {
    app.world().resource::<Preferences>().settings().speed
}

fn step(factor: f64) -> Speed {
    Speed::of(factor).expect("a step")
}

/// `<` and `>` move the speed a step, say it, and write it to the file.
#[test]
fn the_keys_step_the_speed_and_keep_it() {
    let dir = temp_dir("speed-keys");
    let file = dir.join("config.toml");
    let mut app = reader_keeping(file.clone());

    press_key(&mut app, character('>'));
    assert_eq!(speed(&app), step(1.25));
    assert!(
        said(&app).is_some_and(|told| told.contains("1.25×")),
        "{:?}",
        said(&app)
    );
    press_key(&mut app, character('<'));
    press_key(&mut app, character('<'));
    assert_eq!(speed(&app), step(0.75));

    assert_eq!(read(&file).0.speed, step(0.75));
    let _ = std::fs::remove_dir_all(dir);
}

/// Past either end the speed stays, and the reader is told why.
#[test]
fn a_step_past_either_end_is_refused() {
    let mut app = reader_keeping(temp_dir("speed-ends").join("config.toml"));
    for _ in 0..4 {
        press_key(&mut app, character('>'));
    }
    assert_eq!(speed(&app), step(2.0));
    press_key(&mut app, character('>'));
    assert_eq!(speed(&app), step(2.0));
    assert!(
        said(&app).is_some_and(|told| told.contains("最快")),
        "{:?}",
        said(&app)
    );

    for _ in 0..7 {
        press_key(&mut app, character('<'));
    }
    assert_eq!(speed(&app), step(0.5));
    assert!(
        said(&app).is_some_and(|told| told.contains("最慢")),
        "{:?}",
        said(&app)
    );
}

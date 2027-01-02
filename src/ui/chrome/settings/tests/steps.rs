//! The rows of choices in a form too narrow for them side by side.

use super::*;
use crate::client::voice::VoiceKind;
use crate::ui::test_harness::column_of;

/// What the form says from `row`'s name on, its blanks taken out.
fn line_of(app: &App, row: &str) -> String {
    let frame = composed_frame(app);
    let line = (frame.lines()).find_map(|line| line.find(row).map(|at| &line[at..]));
    line.unwrap_or_else(|| panic!("no {row}: {frame}"))
        .replace([' ', '│'], "")
}

/// Every row of choices shows only the one set, between two arrows, where
/// one of them does not fit, and the radios again once they all do.
#[test]
fn a_narrow_form_shows_only_the_choice_set() {
    let mut app = settings_app(None);
    assert_eq!(line_of(&app, "外 觀"), "外觀(•)自動()淺色()深色");

    resize(&mut app, 40, 12);
    assert_eq!(line_of(&app, "語 言"), "語言‹自動›");
    assert_eq!(line_of(&app, "外 觀"), "外觀‹自動›");

    // Room for the appearance's choices but not for the language's.
    resize(&mut app, 54, 24);
    assert_eq!(line_of(&app, "外 觀"), "外觀‹自動›");

    resize(&mut app, 80, 24);
    assert_eq!(line_of(&app, "外 觀"), "外觀(•)自動()淺色()深色");
}

/// A click on a row's arrow goes to the row and takes the choice that way,
/// wrapping round, as the arrow keys do.
#[test]
fn a_click_on_an_arrow_steps_its_row() {
    let mut app = settings_app(None);
    resize(&mut app, 40, 12);
    let frame = composed_frame(&app);
    let row = (frame.lines()).position(|line| line.contains("外 觀"));
    let row = u16::try_from(row.expect("the row")).expect("a row");
    let back = column_of(&app, row, "‹").expect("the arrow");
    let onward = column_of(&app, row, "›").expect("the arrow");
    let theme = |app: &App| app.world().resource::<Preferences>().settings().theme;

    click(&mut app, back, row);
    settle(&mut app);
    assert_eq!(theme(&app), ThemeName::Dark);
    assert_eq!(line_of(&app, "外 觀"), "外觀‹深色›");

    click(&mut app, onward, row);
    settle(&mut app);
    assert_eq!(theme(&app), ThemeName::Auto);

    press_key(&mut app, Key::ArrowRight);
    settle(&mut app);
    assert_eq!(theme(&app), ThemeName::Light);
    assert_eq!(line_of(&app, "外 觀"), "外觀‹淺色›");
}

/// What does not fit beside a box ends on the mark of a cut.
#[test]
fn a_cut_explanation_says_it_was_cut() {
    let mut app = settings_app(None);
    assert!(!line_of(&app, "拼 音").contains('…'));

    resize(&mut app, 40, 12);

    let line = line_of(&app, "拼 音");
    assert!(line.contains('…'), "{line}");
}

/// A voice's name gives way to the mark that its row opens something.
#[test]
fn a_cut_voice_still_says_it_opens() {
    let mut settings = fixture_settings();
    settings.voice = VoiceKind::Kokoro;
    settings.speaker = Some("af_maple".to_owned());
    let mut app = book_app_with(settings, None, None);
    press_key(&mut app, character(','));
    resize(&mut app, 40, 24);

    assert_eq!(line_of(&app, "Kokoro"), "Kokoro·af_map…›");
}

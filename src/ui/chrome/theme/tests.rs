use crate::client::settings::ThemeName;
use plurimus::ratatui_core::style::{Color, Modifier, Style};

use super::{Palette, Theme, builtins};

/// Every colour a palette names is RGB, so a look made from it can take it,
/// and only the dimmed tones keep a modifier for what a colour could say:
/// a tone's colour has no one dimmer colour.
#[test]
fn every_palette_is_rgb_and_marks_by_colour() {
    let rgb = |color: Option<Color>| color.is_none_or(|color| matches!(color, Color::Rgb(..)));
    for palette in [builtins::LIGHT, builtins::DARK] {
        let theme = palette.theme();
        let ground = palette.ground.expect("a ground of its own");
        assert!(rgb(Some(ground.fg)) && rgb(Some(ground.bg)), "{ground:?}");
        let styles = [
            palette.text,
            palette.dim,
            palette.accent,
            palette.focus,
            palette.selection,
            palette.border,
            palette.border_focused,
            palette.playing,
            palette.playing_word,
            palette.unspoken,
            palette.translation,
            palette.warning,
            palette.good,
            palette.openable,
            palette.toned_playing,
        ]
        .into_iter()
        .chain(palette.tones)
        .chain([palette.ui_theme().pressed]);
        for style in styles {
            assert!(rgb(style.fg) && rgb(style.bg), "{style:?}");
            let marks = Modifier::REVERSED | Modifier::DIM;
            assert!(!style.add_modifier.intersects(marks), "{style:?}");
        }
        assert_eq!(
            theme.toned_unspoken,
            Style::new().add_modifier(Modifier::DIM)
        );
    }
}

/// Where nothing says otherwise the reader opens dark.
#[test]
fn the_reader_opens_dark() {
    assert_eq!(Theme::new(), builtins::DARK.theme());
    assert_eq!(Palette::named(ThemeName::Auto, None), builtins::DARK);
}

/// A theme with colours of its own decides the ground too, and both the
/// reader's styles and the stock widgets' are drawn from its roles.
#[test]
fn light_and_dark_ground_the_screen_and_style_both_from_their_roles() {
    for (name, palette) in [
        (ThemeName::Light, builtins::LIGHT),
        (ThemeName::Dark, builtins::DARK),
    ] {
        let theme = Palette::named(name, None).theme();
        let stock = palette.ui_theme();
        assert!(theme.ground.is_some(), "{name:?}");
        assert_eq!(theme.playing, palette.playing, "{name:?}");
        assert_eq!(theme.translation, palette.translation, "{name:?}");
        assert_eq!(theme.picked, palette.selection, "{name:?}");
        assert_eq!(stock.focused, palette.border_focused, "{name:?}");
        assert_eq!(stock.hovered, palette.accent, "{name:?}");
        assert_eq!(stock.selection, palette.selection, "{name:?}");
    }
    assert_ne!(builtins::LIGHT, builtins::DARK);
}

/// `auto` reads the terminal's ground from `COLORFGBG`: light on 7 or 15,
/// and dark on anything else, or where it says nothing.
#[test]
fn auto_reads_the_ground_the_terminal_names() {
    let auto = |ground| Palette::named(ThemeName::Auto, ground);
    assert_eq!(auto(Some("0;15")), builtins::LIGHT);
    assert_eq!(auto(Some("0;7")), builtins::LIGHT);
    assert_eq!(auto(Some("15;0")), builtins::DARK);
    assert_eq!(auto(Some("7;default;8")), builtins::DARK);
    assert_eq!(auto(Some("15;4")), builtins::DARK);
    assert_eq!(auto(Some("default;default")), builtins::DARK);
    assert_eq!(auto(None), builtins::DARK);
}

//! The two looks the reader ships with.

use plurimus::ratatui_core::style::{Color, Modifier, Style};

use super::{Ground, Palette};

/// How much of its ink a dimmed glyph keeps in a window.
const DIM_OPACITY: u8 = 60;

/// Light's, dimming less: a tone's colour at the usual opacity fades into
/// the paper.
const LIGHT_DIM_OPACITY: u8 = 80;

const LIGHT_INK: Color = Color::Rgb(40, 42, 46);
const LIGHT_PAPER: Color = Color::Rgb(250, 250, 246);
const LIGHT_DIM: Color = Color::Rgb(112, 116, 124);
const LIGHT_ACCENT: Color = Color::Rgb(28, 98, 196);
const LIGHT_FOCUS: Color = Color::Rgb(214, 226, 244);
const LIGHT_BORDER: Color = Color::Rgb(168, 172, 180);
const LIGHT_GREEN: Color = Color::Rgb(22, 122, 58);
const LIGHT_UNSPOKEN: Color = Color::Rgb(150, 152, 158);
const LIGHT_TEAL: Color = Color::Rgb(0, 112, 132);
const LIGHT_RED: Color = Color::Rgb(186, 38, 38);
// Pleco's tone colours, darkened to read on paper.
const LIGHT_TONES: [Color; 5] = [
    Color::Rgb(206, 0, 0),
    Color::Rgb(0, 140, 26),
    Color::Rgb(22, 36, 220),
    Color::Rgb(128, 0, 180),
    Color::Rgb(120, 120, 120),
];

/// Dark ink on paper.
pub const LIGHT: Palette = Palette {
    text: Style::new(),
    dim: Style::new().fg(LIGHT_DIM),
    accent: Style::new().fg(LIGHT_ACCENT),
    focus: Style::new().bg(LIGHT_FOCUS),
    selection: Style::new().bg(LIGHT_FOCUS).add_modifier(Modifier::BOLD),
    border: Style::new().fg(LIGHT_BORDER),
    border_focused: Style::new().fg(LIGHT_ACCENT).add_modifier(Modifier::BOLD),
    playing: Style::new().fg(LIGHT_GREEN),
    playing_word: Style::new().fg(LIGHT_PAPER).bg(LIGHT_GREEN),
    unspoken: Style::new().fg(LIGHT_UNSPOKEN),
    translation: Style::new().fg(LIGHT_TEAL),
    warning: Style::new().fg(LIGHT_RED),
    good: Style::new().fg(LIGHT_GREEN),
    openable: Style::new().fg(LIGHT_ACCENT),
    tones: tone_styles(LIGHT_TONES),
    toned_unspoken: Style::new().add_modifier(Modifier::DIM),
    toned_playing: Style::new().add_modifier(Modifier::BOLD),
    dim_opacity: LIGHT_DIM_OPACITY,
    ground: Some(Ground {
        fg: LIGHT_INK,
        bg: LIGHT_PAPER,
    }),
};

const DARK_INK: Color = Color::Rgb(218, 218, 212);
const DARK_PAPER: Color = Color::Rgb(28, 30, 34);
const DARK_DIM: Color = Color::Rgb(134, 138, 146);
const DARK_ACCENT: Color = Color::Rgb(110, 176, 240);
const DARK_FOCUS: Color = Color::Rgb(64, 72, 90);
const DARK_BORDER: Color = Color::Rgb(86, 92, 104);
const DARK_GREEN: Color = Color::Rgb(150, 200, 120);
const DARK_UNSPOKEN: Color = Color::Rgb(112, 116, 124);
const DARK_TEAL: Color = Color::Rgb(96, 190, 200);
const DARK_RED: Color = Color::Rgb(232, 112, 118);
// Pleco's tone colours, lightened to read on a dark ground.
const DARK_TONES: [Color; 5] = [
    Color::Rgb(255, 128, 128),
    Color::Rgb(128, 255, 128),
    Color::Rgb(112, 112, 255),
    Color::Rgb(223, 128, 255),
    Color::Rgb(198, 198, 198),
];

/// Light ink on a dark ground.
pub const DARK: Palette = Palette {
    text: Style::new(),
    dim: Style::new().fg(DARK_DIM),
    accent: Style::new().fg(DARK_ACCENT),
    focus: Style::new().bg(DARK_FOCUS),
    selection: Style::new().bg(DARK_FOCUS).add_modifier(Modifier::BOLD),
    border: Style::new().fg(DARK_BORDER),
    border_focused: Style::new().fg(DARK_ACCENT).add_modifier(Modifier::BOLD),
    playing: Style::new().fg(DARK_GREEN),
    playing_word: Style::new().fg(DARK_PAPER).bg(DARK_GREEN),
    unspoken: Style::new().fg(DARK_UNSPOKEN),
    translation: Style::new().fg(DARK_TEAL),
    warning: Style::new().fg(DARK_RED),
    good: Style::new().fg(DARK_GREEN),
    openable: Style::new().fg(DARK_ACCENT),
    tones: tone_styles(DARK_TONES),
    toned_unspoken: Style::new().add_modifier(Modifier::DIM),
    toned_playing: Style::new().add_modifier(Modifier::BOLD),
    dim_opacity: DIM_OPACITY,
    ground: Some(Ground {
        fg: DARK_INK,
        bg: DARK_PAPER,
    }),
};

/// A style for each tone, in its colour.
const fn tone_styles(colours: [Color; 5]) -> [Style; 5] {
    let [first, second, third, fourth, neutral] = colours;
    [
        Style::new().fg(first),
        Style::new().fg(second),
        Style::new().fg(third),
        Style::new().fg(fourth),
        Style::new().fg(neutral),
    ]
}

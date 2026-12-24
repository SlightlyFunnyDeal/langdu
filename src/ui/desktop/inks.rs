//! A cell's colours in the window, where the terminal would have chosen
//! them itself.

use bevy_color::{Alpha, Color};
use plurimus::ratatui_core::style::{Color as CellColor, Modifier, Style};

use crate::ui::chrome::theme::Theme;

/// What a percentage is out of.
const PERCENT: f32 = 100.0;

/// `color` in the window; nothing for the terminal's own.
pub(super) fn window_color(color: CellColor) -> Option<Color> {
    let rgb = |red, green, blue| Some(Color::srgb_u8(red, green, blue));
    match color {
        CellColor::Reset => None,
        CellColor::Rgb(red, green, blue) => rgb(red, green, blue),
        CellColor::Black => rgb(0, 0, 0),
        CellColor::Red => rgb(205, 49, 49),
        CellColor::Green => rgb(13, 188, 121),
        CellColor::Yellow => rgb(229, 229, 16),
        CellColor::Blue => rgb(36, 114, 200),
        CellColor::Magenta => rgb(188, 63, 188),
        CellColor::Cyan => rgb(17, 168, 205),
        CellColor::Gray => rgb(204, 204, 204),
        CellColor::DarkGray => rgb(118, 118, 118),
        CellColor::LightRed => rgb(241, 76, 76),
        CellColor::LightGreen => rgb(35, 209, 139),
        CellColor::LightYellow => rgb(245, 245, 67),
        CellColor::LightBlue => rgb(59, 142, 234),
        CellColor::LightMagenta => rgb(214, 112, 214),
        CellColor::LightCyan => rgb(41, 184, 219),
        CellColor::White => rgb(242, 242, 242),
        CellColor::Indexed(index) => indexed(index),
    }
}

/// An entry of the 256-colour palette: the sixteen, the cube, the greys.
fn indexed(index: u8) -> Option<Color> {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match index {
        0..16 => window_color(match index {
            0 => CellColor::Black,
            1 => CellColor::Red,
            2 => CellColor::Green,
            3 => CellColor::Yellow,
            4 => CellColor::Blue,
            5 => CellColor::Magenta,
            6 => CellColor::Cyan,
            7 => CellColor::Gray,
            8 => CellColor::DarkGray,
            9 => CellColor::LightRed,
            10 => CellColor::LightGreen,
            11 => CellColor::LightYellow,
            12 => CellColor::LightBlue,
            13 => CellColor::LightMagenta,
            14 => CellColor::LightCyan,
            _ => CellColor::White,
        }),
        16..232 => {
            let cube = index - 16;
            let level = |step: u8| LEVELS[usize::from(step % 6)];
            Some(Color::srgb_u8(
                level(cube / 36),
                level(cube / 6),
                level(cube),
            ))
        }
        _ => {
            let grey = 8 + (index - 232) * 10;
            Some(Color::srgb_u8(grey, grey, grey))
        }
    }
}

/// A style's ink and ground in the window, over the theme's own.
pub(super) fn inked(style: Style, theme: &Theme) -> (Color, Option<Color>) {
    let ground = theme.ground;
    let theme_ink = ground
        .and_then(|ground| window_color(ground.fg))
        .unwrap_or(Color::WHITE);
    let ink = style.fg.and_then(window_color).unwrap_or(theme_ink);
    let paper = style.bg.and_then(window_color);
    let (ink, paper) = if style.add_modifier.contains(Modifier::REVERSED) {
        let theme_paper = ground
            .and_then(|ground| window_color(ground.bg))
            .unwrap_or(Color::BLACK);
        (paper.unwrap_or(theme_paper), Some(ink))
    } else {
        (ink, paper)
    };
    if style.add_modifier.contains(Modifier::DIM) {
        return (
            ink.with_alpha(f32::from(theme.dim_opacity) / PERCENT),
            paper,
        );
    }
    (ink, paper)
}

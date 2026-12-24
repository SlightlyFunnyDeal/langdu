//! The pointer as a terminal reports it, written into the message queue,
//! and where what it is aimed at is drawn.

use bevy_app::App;
use bevy_ecs::prelude::{Component, In, With};
use bevy_input::ButtonState;
use plurimus::input::{KeyModifiers, MouseButton, TerminalInput};
use plurimus::ratatui_core::layout::{Position, Rect};
use plurimus::terminal::TerminalSize;
use plurimus::widget::UiArea;

use plurimus::ui::ComputedWidgetArea;

use super::{composed_frame, placed_at, symbol_at};
use crate::ui::chrome::hints::Press;
use crate::ui::chrome::hints::bar::HintTargets;
use crate::ui::chrome::layout::{Slot, fixed};
use crate::ui::reading::popup::Popup;
use crate::ui::text::display_width;

/// Where the one widget marked `M` is laid out.
pub fn marked<M: Component>(app: &App) -> Rect {
    let mut marked = app
        .world()
        .try_query_filtered::<&UiArea, With<M>>()
        .expect("the widget is spawned");
    fixed(*marked.single(app.world()).expect("one of it"))
}

/// The cell of the page `glyph` is drawn in, found in what was drawn.
pub fn drawn_cell(app: &App, glyph: &str) -> (u16, u16) {
    let page = placed_at(app, Slot::Page);
    (page.top()..page.bottom())
        .flat_map(|y| (page.left()..page.right()).map(move |x| (x, y)))
        .find(|(x, y)| symbol_at(app, *x, *y) == glyph)
        .expect("the glyph is drawn")
}

/// Where the definition card is drawn, if one is open.
pub fn popup(app: &mut App) -> Option<Rect> {
    let world = app.world_mut();
    let mut popups = world.query_filtered::<&ComputedWidgetArea, With<Popup>>();
    popups.iter(world).next().map(|area| area.0)
}

/// A left click on the cell at `(x, y)`, pressed and released, ticking
/// after each; the press places the pointer, as a terminal's does.
pub fn click_at(app: &mut App, x: u16, y: u16) {
    press_at(app, x, y);
    release_at(app, x, y);
}

/// The left button pressed on the cell at `(x, y)` and held, ticking.
pub fn press_at(app: &mut App, x: u16, y: u16) {
    button_at(app, Position::new(x, y), ButtonState::Pressed);
}

/// The held button let go of on the cell at `(x, y)`, ticking.
pub fn release_at(app: &mut App, x: u16, y: u16) {
    button_at(app, Position::new(x, y), ButtonState::Released);
}

fn button_at(app: &mut App, at: Position, state: ButtonState) {
    app.world_mut()
        .run_system_cached_with(write_click, (at, state))
        .expect("the sink runs against the terminal plugin's resources");
    app.update();
}

fn write_click(In((at, state)): In<(Position, ButtonState)>, mut input: TerminalInput) {
    input.button(MouseButton::Left, state, at, KeyModifiers::default());
}

/// Two clicks on the cell at `(x, y)`, well inside the time that makes
/// them one double click.
pub fn double_click_at(app: &mut App, x: u16, y: u16) {
    click_at(app, x, y);
    click_at(app, x, y);
}

/// A notch of the wheel at `(x, y)`, down or up, ticking after it.
pub fn wheel_at(app: &mut App, x: u16, y: u16, is_down: bool) {
    let notch = if is_down { -1 } else { 1 };
    app.world_mut()
        .run_system_cached_with(write_wheel, (Position::new(x, y), notch))
        .expect("the sink runs against the terminal plugin's resources");
    app.update();
}

fn write_wheel(In((at, notch)): In<(Position, i32)>, mut input: TerminalInput) {
    input.wheel(at, 0, notch, KeyModifiers::default());
}

/// The column on row `y` a run of `glyphs` starts at, matched glyph by
/// glyph with a wide glyph's second cell stepped over, whoever drew it.
pub fn column_of(app: &App, y: u16, glyphs: &str) -> Option<u16> {
    let width = app.world().resource::<TerminalSize>().cols;
    let mut drawn = Vec::new();
    let mut x = 0;
    while x < width {
        let symbol = symbol_at(app, x, y);
        drawn.push((x, symbol.chars().next().unwrap_or(' ')));
        x += display_width(symbol).max(1);
    }
    let wanted: Vec<char> = glyphs.chars().collect();
    drawn
        .windows(wanted.len())
        .find(|run| {
            run.iter()
                .map(|(_, glyph)| *glyph)
                .eq(wanted.iter().copied())
        })
        .map(|run| run[0].0)
}

/// The first cell a run of `glyphs` is drawn in, whoever drew it, as a click
/// takes it.
pub fn drawn_at(app: &App, glyphs: &str) -> (u16, u16) {
    let rows = app.world().resource::<TerminalSize>().rows;
    (0..rows)
        .find_map(|y| Some((column_of(app, y, glyphs)?, y)))
        .unwrap_or_else(|| panic!("{glyphs} is not drawn:\n{}", composed_frame(app)))
}

/// Lays the reader out for a finger, as the setting does.
pub fn touch_on(app: &mut App) {
    super::change_setting(app, &crate::client::settings::Setting::Touch(true));
    app.update();
}

/// Where the row along the bottom drew the key or button running `line`.
pub fn target_of(app: &App, line: &'static str) -> Rect {
    app.world()
        .resource::<HintTargets>()
        .0
        .iter()
        .find(|(_, press)| *press == Press::Line(line))
        .map_or_else(
            || panic!("nothing on the row runs {line}"),
            |(rect, _)| *rect,
        )
}

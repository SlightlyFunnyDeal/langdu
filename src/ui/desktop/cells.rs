//! The grid the window draws on: a cell half the face's size across and a
//! quarter more than it down, whole in the display's own pixels, every
//! `Rem`, `Em`, font size and line height pinned to it, the window measured
//! in it, and the size stepped by the zoom keys.

use crate::client::settings::{Setting, Zoom};
use bevy_app::{App, PostUpdate, PreUpdate};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{IntoScheduleConfigs, Query, Res, ResMut, Single, With};
use bevy_input::InputSystems;
use bevy_input::keyboard::{Key, KeyboardInput};
use bevy_math::Vec2;
use bevy_text::{EmSize, FontSize, LineHeight, RemSize, TextFont};
use bevy_ui::{Node, UiSystems};
use bevy_window::{PrimaryWindow, Window, WindowResizeConstraints};
use plurimus::input::{HeldModifiers, KeyModifiers};
use plurimus::render::CameraSystems;
use plurimus::terminal::{CellSize, TerminalSize};

use super::pictures::fit_pictures;
use crate::ui::chrome::guard::MIN_SIZE;
use crate::ui::chrome::toast::Toasts;
use crate::ui::settings::Preferences;

/// A row leaves this much of the face's size between lines.
const LINE_SPACING: f32 = 1.25;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PreUpdate,
        (
            step_zoom.after(InputSystems),
            follow_zoom,
            fit_pictures,
            size_in_cells.before(CameraSystems::SyncSize),
        )
            .chain(),
    );
    app.add_systems(
        PostUpdate,
        (
            (pin_fonts, pin_line_heights).before(UiSystems::Content),
            size_ems.after(UiSystems::Content).before(UiSystems::Layout),
        ),
    );
}

/// A cell at `zoom` on a display drawing `scale` pixels to the logical
/// one, in logical pixels. A monospace face advances half its size, which
/// nothing measures at run time. The cell is a whole number of the
/// display's pixels each way, its height from the width it came to: the
/// layout rounds a node within its parent, so a widget starting on a part
/// of a pixel is drawn with a pixel between its rows, or one shared.
pub fn cell_of(zoom: Zoom, scale: f32) -> Vec2 {
    let width = (f32::from(zoom.pixels()) / 2.0 * scale).round().max(1.0);
    Vec2::new(width, (width * 2.0 * LINE_SPACING).round()) / scale
}

/// What a window opens at before it has been left at a size of its own.
const OPENING_SIZE: TerminalSize = TerminalSize::new(80, 24);

/// The smallest window the reader is laid out in, at `cell`.
pub fn window_floor(cell: Vec2) -> Vec2 {
    window_of(MIN_SIZE, cell)
}

/// The window opened where none was kept, at `cell`.
pub fn window_opening(cell: Vec2) -> Vec2 {
    window_of(OPENING_SIZE, cell)
}

/// A window of `size` cells, in logical pixels.
fn window_of(size: TerminalSize, cell: Vec2) -> Vec2 {
    Vec2::new(f32::from(size.cols), f32::from(size.rows)) * cell
}

/// Keeps `window` no smaller than `floor`.
pub fn constrain(window: &mut Window, floor: Vec2) {
    window.resize_constraints = WindowResizeConstraints {
        min_width: floor.x,
        min_height: floor.y,
        ..WindowResizeConstraints::default()
    };
}

/// What the zoom keys are held with: the command key on a Mac, Ctrl
/// elsewhere, as every native app reads them.
const fn is_zoom_held(held: KeyModifiers) -> bool {
    if cfg!(target_os = "macos") {
        held.super_key
    } else {
        held.ctrl
    }
}

/// The zoom `input` asks for from `zoom`: a step up for `=` or `+`, down
/// for `-`, and the starting size for `0`.
fn zoom_asked(input: &KeyboardInput, zoom: Zoom) -> Option<Zoom> {
    let Key::Character(typed) = &input.logical_key else {
        return None;
    };
    match typed.as_str() {
        "=" | "+" => zoom.stepped(true),
        "-" => zoom.stepped(false),
        "0" => Some(Zoom::default()),
        _ => None,
    }
}

fn step_zoom(
    mut keys: MessageReader<KeyboardInput>,
    held: HeldModifiers,
    mut preferences: ResMut<Preferences>,
    mut toasts: ResMut<Toasts>,
) {
    let is_held = is_zoom_held(held.get());
    for input in keys.read() {
        if !is_held || !input.state.is_pressed() {
            continue;
        }
        let zoom = preferences.settings().zoom;
        let Some(asked) = zoom_asked(input, zoom).filter(|asked| *asked != zoom) else {
            continue;
        };
        if let Err(why) = preferences.change(&Setting::Zoom(asked)) {
            toasts.warn(why);
        }
    }
}

/// The cell, the rem and the window's floor follow the zoom set and the
/// display's scale, which a window learns only once it is open and again
/// on another display. A window smaller than its new floor grows to it.
fn follow_zoom(
    preferences: Res<Preferences>,
    mut cell_size: ResMut<CellSize>,
    mut rem: ResMut<RemSize>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    let scale = window.scale_factor();
    let cell = cell_of(preferences.settings().zoom, scale);
    if cell_size.set_if_neq(CellSize {
        x: cell.x,
        y: cell.y,
    }) {
        rem.set_if_neq(RemSize(cell.y));
        let floor = window_floor(cell);
        constrain(&mut window, floor);
        // In the display's pixels, where the floor is whole: a logical
        // size is cut down to them, which can lose the last column.
        let least = (floor * scale).round().as_uvec2();
        let grown = window.physical_size().max(least);
        if grown != window.physical_size() {
            window.resolution.set_physical_resolution(grown.x, grown.y);
        }
    }
}

/// What the reader lays itself out by: the window in whole cells.
pub(super) fn size_in_cells(
    window: Single<&Window, With<PrimaryWindow>>,
    cell: Res<CellSize>,
    mut size: ResMut<TerminalSize>,
) {
    // A cell is a whole number of the display's pixels and seldom of
    // logical ones, so a window of exactly 13 cells can divide to
    // 12.999999. A thousandth of a cell is under a pixel at any size.
    let whole = (window.resolution.size() / cell.vec() + 1e-3).floor();
    size.set_if_neq(TerminalSize::new(whole.x as u16, whole.y as u16));
}

/// Every node's em is a cell's width, where bevy would make it a text
/// node's font size; all of them again when the cell changes.
fn size_ems(cell: Res<CellSize>, mut ems: Query<&mut EmSize, With<Node>>) {
    let em = EmSize(cell.x);
    for mut size in &mut ems {
        if cell.is_changed() || size.is_changed() {
            size.set_if_neq(em);
        }
    }
}

/// Every text and span is set at the face's size, two cells' width, so
/// that it advances a cell, whatever it was given; all of them again when
/// the cell changes.
fn pin_fonts(cell: Res<CellSize>, mut fonts: Query<&mut TextFont>) {
    let size = FontSize::Px(cell.x * 2.0);
    for mut font in &mut fonts {
        if (cell.is_changed() || font.is_changed()) && font.font_size != size {
            font.font_size = size;
        }
    }
}

/// Every line is a row tall; all of them again when the cell changes.
fn pin_line_heights(cell: Res<CellSize>, mut heights: Query<&mut LineHeight>) {
    let row = LineHeight::Px(cell.y);
    for mut height in &mut heights {
        if cell.is_changed() || height.is_changed() {
            height.set_if_neq(row);
        }
    }
}

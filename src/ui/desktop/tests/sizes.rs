//! The window's sizes: measured in whole cells, zoomed by its keys, and
//! followed by its camera when it is resized.

use crate::client::settings::{Setting, ThemeName, Zoom, read};
use bevy_camera::Camera;
use bevy_ecs::prelude::{ChildOf, Entity, With, World};
use bevy_ecs::system::RunSystemOnce;
use bevy_input::ButtonState;
use bevy_input::keyboard::{Key, KeyCode};
use bevy_math::{UVec2, Vec2};
use bevy_text::{FontSize, TextFont};
use bevy_ui::{
    BackgroundColor, ComputedNode, IsDefaultUiCamera, Node, ResolvedBorderRadius,
    UiGlobalTransform, Val,
};
use bevy_window::{PrimaryWindow, Window, WindowResized, WindowScaleFactorChanged};
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::Stylize;
use plurimus::ratatui_core::text::{Line, Text};
use plurimus::terminal::{CellSize, TerminalSize};
use plurimus::widget::{UiArea, UiWidget};

use super::saying::said_into;
use super::{
    SaidUnder, key_in_window, primary_window, session_keeping, settings_file, type_in_window,
    windowed,
};
use crate::ui::chrome::guard::MIN_SIZE;
use crate::ui::desktop::cells::{cell_of, window_floor};
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{change_setting, fixture_session, run_command, settle};
use plurimus::testing::character;

fn zoom_of(app: &bevy_app::App) -> u8 {
    app.world()
        .resource::<Preferences>()
        .settings()
        .zoom
        .pixels()
}

#[test]
fn the_window_is_measured_in_whole_cells() {
    let mut world = World::new();
    let window = Window {
        resolution: (805, 610).into(),
        ..Window::default()
    };
    world.spawn((window, PrimaryWindow));
    world.insert_resource(CellSize { x: 8.0, y: 20.0 });
    world.insert_resource(TerminalSize::new(1, 1));

    world
        .run_system_once(crate::ui::desktop::cells::size_in_cells)
        .expect("the measure runs");

    assert_eq!(
        *world.resource::<TerminalSize>(),
        TerminalSize::new(100, 30)
    );
}

/// A box's rounded corners turn over their whole stroke's width, which a
/// node of the stroke's own size would halve, and are as heavy as the
/// straight lines they meet, at a fractional scale too.
#[test]
fn rounded_corners_turn_over_their_stroke_as_heavy_as_its_lines() {
    for scale in [1.0, 1.5, 2.0] {
        let mut app = windowed(fixture_session(None));
        let window = primary_window(&mut app);
        scaled_by(&mut app, window, scale);
        run_command(&mut app, "settings-open");
        for _ in 0..4 {
            settle(&mut app);
        }

        let turns = turns(&mut app);
        assert!(turns.len() >= 4, "{turns:?}");
        for (node, turn, stroke) in turns {
            // The stroke's width is rounded to the display's pixels.
            let short = stroke.size().x - turn.border_radius().top_left;
            assert!(short.abs().max_element() < 1.0, "{short} short at {scale}");
            // Only the sides at the corner it turns are in sight.
            let (near, far) = (turn.border().min_inset, turn.border().max_inset);
            let weight = Vec2::new(
                if node.left == Val::ZERO {
                    near.x
                } else {
                    far.x
                },
                if node.top == Val::ZERO { near.y } else { far.y },
            );
            assert_eq!(weight, Vec2::splat(scale.round()), "at {scale}");
        }
    }
}

/// The nodes drawn as a turn, each as it was laid out and beside the stroke
/// that clips it.
fn turns(app: &mut bevy_app::App) -> Vec<(Node, ComputedNode, ComputedNode)> {
    let world = app.world_mut();
    let mut nodes = world.query::<(&Node, &ComputedNode, &ChildOf)>();
    (nodes.iter(world))
        .filter(|(_, turn, _)| turn.border_radius() != ResolvedBorderRadius::ZERO)
        .filter_map(|(node, turn, within)| {
            Some((node.clone(), *turn, *world.get(within.parent())?))
        })
        .collect()
}

/// Puts `window` on a display of `scale`, as one is once it is open.
fn scaled_by(app: &mut bevy_app::App, window: Entity, scale: f32) {
    let mut scaled = app.world_mut().get_mut::<Window>(window).expect("a window");
    scaled.resolution.set_scale_factor_override(Some(scale));
    scaled.resolution.set_physical_resolution(2400, 1800);
    let (width, height) = (2400.0 / scale, 1800.0 / scale);
    app.world_mut().write_message(WindowScaleFactorChanged {
        window,
        scale_factor: f64::from(scale),
    });
    app.world_mut().write_message(WindowResized {
        window,
        width,
        height,
    });
}

/// The zoom keys step the face through its sizes, stopping at either end,
/// and the size set is kept in the settings file.
#[test]
fn the_zoom_keys_step_clamp_and_are_kept() {
    let file = settings_file("zoom");
    let mut app = windowed(session_keeping(&file, ThemeName::Dark));

    chord_in_window(&mut app, '=', KeyCode::Equal);
    settle(&mut app);
    assert_eq!(zoom_of(&app), 18);
    let cell = cell_of(Zoom::of(18).expect("a step"), 1.0);
    assert_eq!(app.world().resource::<CellSize>().y, cell.y);
    assert_eq!(read(&file).0.zoom.pixels(), 18, "the size is kept");

    for _ in 0..10 {
        chord_in_window(&mut app, '-', KeyCode::Minus);
    }
    assert_eq!(zoom_of(&app), 12, "the smallest size holds");

    chord_in_window(&mut app, '0', KeyCode::Digit0);
    assert_eq!(zoom_of(&app), Zoom::default().pixels());
}

/// A text spawned at another size is set at the face's, and a zoom sets
/// every text again.
#[test]
fn every_text_is_set_at_the_cells_size() {
    let file = settings_file("pin");
    let mut app = windowed(session_keeping(&file, ThemeName::Dark));
    let text = app.world_mut().spawn(TextFont::from_font_size(40.0)).id();
    let size = |app: &bevy_app::App| {
        app.world()
            .get::<TextFont>(text)
            .expect("spawned")
            .font_size
    };
    settle(&mut app);
    assert_eq!(size(&app), FontSize::Px(16.0));

    chord_in_window(&mut app, '=', KeyCode::Equal);
    settle(&mut app);

    assert_eq!(size(&app), FontSize::Px(18.0));
}

#[test]
fn a_zoom_key_unheld_types_rather_than_zooms() {
    let file = settings_file("bare");
    let mut app = windowed(session_keeping(&file, ThemeName::Dark));

    type_in_window(&mut app, character('='), KeyCode::Equal);

    assert_eq!(zoom_of(&app), Zoom::default().pixels());
}

/// `key` typed under Ctrl in the window, Ctrl held through it as winit
/// reports a held modifier.
fn chord_in_window(app: &mut bevy_app::App, key: char, code: KeyCode) {
    key_in_window(
        app,
        Key::Control,
        KeyCode::ControlLeft,
        ButtonState::Pressed,
    );
    type_in_window(app, character(key), code);
    key_in_window(
        app,
        Key::Control,
        KeyCode::ControlLeft,
        ButtonState::Released,
    );
}

/// A resized window is the camera's new target, so what is laid out over
/// it follows the new size.
#[test]
fn the_camera_follows_a_resized_window() {
    let mut app = windowed(fixture_session(None));
    settle(&mut app);
    let window = primary_window(&mut app);
    let (width, height) = (1000.0, 700.0);
    let mut resized = app.world_mut().get_mut::<Window>(window).expect("a window");
    resized.resolution.set(width, height);
    app.world_mut().write_message(WindowResized {
        window,
        width,
        height,
    });
    settle(&mut app);

    let world = app.world_mut();
    let target = (world.query_filtered::<&Camera, With<IsDefaultUiCamera>>())
        .single(world)
        .expect("the window's camera")
        .physical_target_size();
    assert_eq!(target, Some(UVec2::new(1000, 700)));
}

/// A ground a row tall that a widget says: the node it is said under, the
/// row it is on there, and the physical pixels of its top and bottom.
struct Ground {
    under: Entity,
    on: i32,
    top: f32,
    bottom: f32,
}

type Said<'a> = (
    &'a Node,
    &'a ComputedNode,
    &'a UiGlobalTransform,
    &'a ChildOf,
);

/// Every such ground, by the node it is under and then by its row.
fn ground_rows(app: &mut bevy_app::App) -> Vec<Ground> {
    let world = app.world_mut();
    let mut grounds = world.query_filtered::<Said, With<BackgroundColor>>();
    let mut rows: Vec<_> = (grounds.iter(world))
        .filter_map(|(node, computed, transform, parent)| {
            let (Val::Rem(top), Val::Rem(height)) = (node.top, node.height) else {
                return None;
            };
            let (middle, half) = (transform.translation.y, computed.size.y / 2.0);
            ((height - 1.0).abs() < 0.01).then(|| Ground {
                under: parent.parent(),
                on: top.round() as i32,
                top: middle - half,
                bottom: middle + half,
            })
        })
        .collect();
    rows.sort_by_key(|ground| (ground.under, ground.on));
    rows
}

/// At a zoom and a scale whose row is a pixel and a half over, what a
/// widget says tiles: each row's top is the row above's bottom, with no
/// pixel of what lies beneath between them, under a widget on an odd row
/// as on an even one.
#[test]
fn a_widgets_rows_tile_at_a_fractional_scale() {
    const SCALE: f32 = 1.5;
    let file = settings_file("tile");
    let mut app = windowed(session_keeping(&file, ThemeName::Dark));
    let window = primary_window(&mut app);
    change_setting(&mut app, &Setting::Zoom(Zoom::of(28).expect("a step")));
    // The scale comes after, as a display's does once the window is open,
    // with no setting changed to bring the cell round to it.
    scaled_by(&mut app, window, SCALE);
    // What was said at the old cell is retired a frame after it is said
    // again, and a new node is laid out the frame after it is spawned.
    for _ in 0..4 {
        settle(&mut app);
    }

    let rows = ground_rows(&mut app);
    let row_px = app.world().resource::<CellSize>().y * SCALE;
    let met: Vec<_> = (rows.windows(2))
        .filter(|pair| pair[0].under == pair[1].under && pair[1].on == pair[0].on + 1)
        .collect();
    for pair in &met {
        let (bottom, top) = (pair[0].bottom, pair[1].top);
        assert!(
            (top - bottom).abs() < 0.01,
            "row {} ends at {bottom} and the row under it starts at {top}",
            pair[0].on
        );
    }
    // The row a widget itself starts on, from where one of its rows is.
    let is_on_odd = |ground: &Ground| ((ground.top / row_px).round() as i32 - ground.on) % 2 != 0;
    assert!(
        met.iter().any(|pair| is_on_odd(&pair[0])),
        "no widget on an odd row had two rows to meet"
    );
}

/// Underlined cells, as a card's reference to another entry is, have a
/// line under them and none under the blanks around them, at least a pixel
/// thick and within its row at every zoom and scale.
#[test]
fn underlined_cells_have_a_line_under_them_at_every_size() {
    let mut app = windowed(fixture_session(None));
    let window = primary_window(&mut app);
    let rows = Text::from(vec![
        Line::from(vec!["參見 ".into(), "默讀".underlined(), " 也作".into()]),
        Line::from(vec!["朗".underlined(), " 同".into()]),
    ]);
    let area = UiArea::Fixed(Rect::new(0, 0, 20, 2));
    let widget = app.world_mut().spawn((UiWidget::new(rows), area)).id();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        scaled_by(&mut app, window, scale);
        for pixels in [12, 14, 16, 18, 20, 24, 28, 32] {
            change_setting(&mut app, &Setting::Zoom(Zoom::of(pixels).expect("a step")));
            for _ in 0..4 {
                settle(&mut app);
            }

            let cell = app.world().resource::<CellSize>().vec() * scale;
            let world = app.world_mut();
            let under = world.get::<SaidUnder>(widget).expect("it is said").0;
            let mut grounds = world.query_filtered::<Said, With<BackgroundColor>>();
            let mut lines: Vec<_> = (grounds.iter(world))
                .filter(|(_, _, _, parent)| said_into(world, parent) == Some(under))
                .filter(|(node, ..)| matches!(node.height, Val::Rem(rows) if rows < 0.5))
                .map(|(_, computed, at, _)| (at.translation - computed.size / 2.0, computed.size))
                .map(|(corner, size)| {
                    let (row, foot) = ((corner.y / cell.y).floor(), corner.y + size.y);
                    assert!(
                        size.y >= 1.0 && foot <= (row + 1.0) * cell.y,
                        "{pixels} at {scale}: {size} from {corner}"
                    );
                    let (from, to) = (corner.x / cell.x, (corner.x + size.x) / cell.x);
                    [row, from.round(), to.round()]
                })
                .collect();
            lines.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let wanted = [[0.0, 5.0, 9.0], [1.0, 0.0, 2.0]];
            assert_eq!(lines, wanted, "{pixels} at {scale}");
        }
    }
}

/// The cell is a whole number of the display's pixels each way at every
/// zoom and scale, its height a quarter more than the font its width
/// gives, and the cell it was wherever that was whole already.
#[test]
fn the_cell_is_whole_in_the_displays_pixels() {
    // A cell in the display's pixels.
    let at = |pixels, scale: f32| cell_of(Zoom::of(pixels).expect("a step"), scale) * scale;
    let is_whole = |value: f32| (value - value.round()).abs() < 1e-3;
    for pixels in [12, 14, 16, 18, 20, 24, 28, 32] {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let cell = at(pixels, scale);
            assert!(
                is_whole(cell.x) && is_whole(cell.y),
                "{pixels} at {scale} is {cell}"
            );
            let row = (cell.x.round() * 2.0 * 1.25).round();
            assert!((cell.y - row).abs() < 1e-3, "{pixels} at {scale}: {cell}");
        }
    }
    for (pixels, size) in [
        (12, 12.0),
        (16, 16.0),
        (20, 20.0),
        (24, 24.0),
        (28, 28.0),
        (32, 32.0),
    ] {
        assert_eq!(at(pixels, 1.0), Vec2::new(size / 2.0, size * 1.25));
        assert_eq!(at(pixels, 2.0), Vec2::new(size, size * 2.5));
    }
    // The pair the gaps were measured at, and the nearest one to the
    // starting size that an ordinary display shows them at.
    assert!((at(28, 1.5) - Vec2::new(21.0, 53.0)).abs().max_element() < 1e-3);
    assert_eq!(at(18, 1.0), Vec2::new(9.0, 23.0));
}

/// A window at its floor grows with a zoom that raises the floor, to a
/// size the reader is laid out in, at a scale whose cells are no whole
/// number of logical pixels as at any other.
#[test]
fn a_window_at_its_floor_grows_with_the_cell() {
    for scale in [1.0, 1.2, 1.25, 1.5, 1.75] {
        let file = settings_file("grow");
        let mut app = windowed(session_keeping(&file, ThemeName::Dark));
        let window = primary_window(&mut app);
        let mut scaled = app.world_mut().get_mut::<Window>(window).expect("a window");
        scaled.resolution.set_scale_factor_override(Some(scale));
        let floor = window_floor(cell_of(Zoom::default(), scale));
        scaled.resolution.set(floor.x, floor.y);

        for pixels in [18, 20, 24, 28, 32] {
            chord_in_window(&mut app, '=', KeyCode::Equal);
            settle(&mut app);

            let cell = cell_of(Zoom::of(pixels).expect("a step"), scale);
            let size = (app.world().get::<Window>(window).expect("a window"))
                .resolution
                .size();
            let floor = window_floor(cell) - Vec2::splat(1e-3);
            assert!(size.cmpge(floor).all(), "{size} under {floor} at {scale}");
            assert_eq!(
                *app.world().resource::<TerminalSize>(),
                MIN_SIZE,
                "{pixels} at {scale}"
            );
        }
    }
}

/// A window with room above its floor keeps its size as the text grows, up
/// to the largest there is, and has fewer cells instead.
#[test]
fn a_window_with_room_keeps_its_size_as_the_text_grows() {
    let file = settings_file("room");
    let mut app = windowed(session_keeping(&file, ThemeName::Dark));
    let window = primary_window(&mut app);
    let size = |app: &bevy_app::App| {
        (app.world().get::<Window>(window).expect("a window"))
            .resolution
            .size()
    };
    let opened = size(&app);
    assert_eq!(
        *app.world().resource::<TerminalSize>(),
        TerminalSize::new(80, 24)
    );

    for _ in [18, 20, 24, 28, 32] {
        chord_in_window(&mut app, '=', KeyCode::Equal);
        settle(&mut app);
        assert_eq!(size(&app), opened);
    }

    assert_eq!(*app.world().resource::<TerminalSize>(), MIN_SIZE);
}

//! A touchpad's swipe as a wheel's notches: its many small scrolls add up,
//! and only every few rows of them is a step, where each would otherwise be
//! one, and a step on the page turns it.

use bevy_app::{App, First};
use bevy_ecs::message::MessageMutator;
use bevy_ecs::prelude::{IntoScheduleConfigs, Local, Res};
use bevy_input::mouse::MouseScrollUnit;
use bevy_input::touch::TouchPhase;
use bevy_math::Vec2;
use plurimus::bevy_picking::PickingSystems;
use plurimus::bevy_picking::pointer::{PointerAction, PointerInput};
use plurimus::terminal::CellSize;

/// How many rows of a swipe make one step: about what a wheel's notch
/// scrolls in a browser.
const ROWS_A_STEP: f32 = 3.0;

pub fn plugin(app: &mut App) {
    app.add_systems(
        First,
        gather_swipes
            .after(PickingSystems::Input)
            .before(PickingSystems::PostInput),
    );
}

/// Each scroll as a step of one line once enough of it has added up - three
/// rows of pixels, or a whole line, a touchpad on X11 reporting fractions of
/// one - and as no movement before that, so a wheel's notch is one step.
fn gather_swipes(
    mut inputs: MessageMutator<PointerInput>,
    cell: Res<CellSize>,
    mut unspent: Local<Vec2>,
) {
    for input in inputs.read() {
        let PointerAction::Scroll { unit, x, y, phase } = &mut input.action else {
            continue;
        };
        let step = match unit {
            MouseScrollUnit::Pixel => ROWS_A_STEP * cell.vec().y,
            MouseScrollUnit::Line => 1.0,
        };
        if *phase == TouchPhase::Started {
            *unspent = Vec2::ZERO;
        }
        *x = spend(&mut unspent.x, *x, step);
        *y = spend(&mut unspent.y, *y, step);
        *unit = MouseScrollUnit::Line;
    }
}

/// Adds `delta` to what is `unspent` and takes a step's worth back out:
/// one step its way, or none, what is left over kept under a step so a
/// long one cannot carry the next. Turning back drops what was gathered,
/// so a reversed swipe answers at once.
fn spend(unspent: &mut f32, delta: f32, step: f32) -> f32 {
    if *unspent * delta < 0.0 {
        *unspent = 0.0;
    }
    *unspent += delta;
    if unspent.abs() < step {
        return 0.0;
    }
    let sign = unspent.signum();
    *unspent = (*unspent - sign * step) % step;
    sign
}

#[cfg(test)]
mod tests {
    use bevy_camera::NormalizedRenderTarget;
    use bevy_ecs::message::{MessageCursor, Messages};
    use bevy_ecs::prelude::Entity;
    use bevy_window::WindowRef;
    use plurimus::bevy_picking::pointer::{Location, PointerId};

    use super::*;

    fn scrolled(unit: MouseScrollUnit, y: f32) -> PointerInput {
        let window = WindowRef::Primary.normalize(Some(Entity::PLACEHOLDER));
        let location = Location {
            target: NormalizedRenderTarget::Window(window.expect("a window")),
            position: Vec2::ZERO,
        };
        let action = PointerAction::Scroll {
            unit,
            x: 0.0,
            y,
            phase: TouchPhase::Moved,
        };
        PointerInput::new(PointerId::Mouse, location, action)
    }

    /// Twelve swipes of a fifth of a step each come out as two steps of a
    /// line, the rest as no movement; a wheel's notch as one step; and ten
    /// quarters of a line, as X11 reports a touchpad, as two more.
    #[test]
    fn a_swipe_comes_out_as_line_steps_and_a_notch_as_itself() {
        let mut app = App::new();
        app.add_message::<PointerInput>();
        app.insert_resource(CellSize::default());
        app.add_systems(First, gather_swipes);
        let fifth = ROWS_A_STEP * CellSize::default().vec().y / 5.0;
        let world = app.world_mut();
        for _ in 0..12 {
            world.write_message(scrolled(MouseScrollUnit::Pixel, -fifth));
        }
        world.write_message(scrolled(MouseScrollUnit::Line, 1.0));
        for _ in 0..10 {
            world.write_message(scrolled(MouseScrollUnit::Line, 0.25));
        }

        app.update();

        let gone = app.world().resource::<Messages<PointerInput>>();
        let scrolls: Vec<(MouseScrollUnit, f32)> = (MessageCursor::default().read(gone))
            .filter_map(|input| match input.action {
                PointerAction::Scroll { unit, y, .. } => Some((unit, y)),
                _ => None,
            })
            .collect();
        assert!(
            scrolls
                .iter()
                .all(|(unit, _)| *unit == MouseScrollUnit::Line)
        );
        let steps: Vec<f32> = (scrolls.iter().map(|(_, y)| *y))
            .filter(|y| *y != 0.0)
            .collect();
        assert_eq!(steps, [-1.0, -1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn a_step_is_spent_from_enough_pixels_and_turning_back_drops_the_rest() {
        let mut unspent = 0.0;
        let steps: Vec<f32> = (0..10).map(|_| spend(&mut unspent, -20.0, 60.0)).collect();

        assert_eq!(steps.iter().filter(|step| **step != 0.0).count(), 3);
        assert!(steps.iter().all(|step| *step <= 0.0));
        assert_eq!(spend(&mut unspent, 20.0, 60.0), 0.0);
        assert!((unspent - 20.0).abs() < f32::EPSILON);
    }
}

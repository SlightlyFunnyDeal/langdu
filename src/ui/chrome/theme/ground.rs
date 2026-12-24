//! The theme's ground under everything: a cell a widget left at the
//! terminal's own colours is drawn in the theme's instead.
//!
//! A pass over the composed frame rather than a style at every widget, so
//! the rule holds for a stock widget, one built with no theme in reach,
//! and one not yet written alike. A theme with no ground leaves the frame
//! as it was drawn.

use bevy_app::App;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Res, ResMut, Resource};
use plurimus::ratatui_core::style::Color;
use plurimus::render::{
    CompositeSystems, FrameBuffer, MainWorld, TerminalRenderApp, TerminalRenderAppExt,
};

use super::{Ground, Theme};

/// What the frame is grounded in, as the render world holds it.
#[derive(Debug, Default, PartialEq, Eq, Resource)]
struct Grounding(Option<Ground>);

/// Grounds every frame in the theme worn when it is drawn.
pub fn add_ground(app: &mut App) {
    app.add_extract_systems(extract_ground);
    app.sub_app_mut(TerminalRenderApp)
        .init_resource::<Grounding>();
    app.add_terminal_systems(CompositeSystems::PostProcess, paint_ground);
}

fn extract_ground(main_world: Res<MainWorld>, mut grounding: ResMut<Grounding>) {
    grounding.set_if_neq(Grounding(main_world.resource::<Theme>().ground));
}

fn paint_ground(grounding: Res<Grounding>, mut frame: ResMut<FrameBuffer>) {
    let Some(ground) = grounding.0 else {
        return;
    };
    for cell in &mut frame.0.content {
        if cell.fg == Color::Reset {
            cell.fg = ground.fg;
        }
        if cell.bg == Color::Reset {
            cell.bg = ground.bg;
        }
    }
}

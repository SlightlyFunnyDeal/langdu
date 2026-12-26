//! Says in the session log when the first frame is drawn, which ends a start:
//! `.github/scripts/starts.sh` waits for it.

use bevy_app::App;
use bevy_ecs::prelude::{IntoScheduleConfigs, run_once};
#[cfg(not(target_arch = "wasm32"))]
use bevy_render::{Render, RenderApp, RenderSystems};
use plurimus::render::{TerminalRenderAppExt, TerminalRenderSystems};

/// Says when the terminal's backend has written its first frame.
pub fn say_first_in_terminal(app: &mut App) {
    app.add_terminal_systems(TerminalRenderSystems::Cleanup, drawn.run_if(run_once));
}

/// Says when the renderer is through with the window's first frame; a session
/// with no graphics backend has no renderer, and nothing to say.
#[cfg(not(target_arch = "wasm32"))]
pub fn say_first_in_window(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(
            Render,
            drawn.run_if(run_once).in_set(RenderSystems::Cleanup),
        );
    }
}

fn drawn() {
    tracing::info!("the first frame was drawn");
}

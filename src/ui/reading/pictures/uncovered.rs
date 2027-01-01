//! When a page's picture can be drawn in its own pixels. It always stands on
//! the page in half-blocks, and a terminal or a page of a browser draws the
//! pixels over them while nothing else covers any: what covers a picture is
//! seen in the frame, so nothing that opens over a page has to say so.

use bevy_app::App;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{IntoScheduleConfigs, Res, ResMut, Resource};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::{
    CompositeSystems, Extract, FrameBuffer, TerminalRenderApp, TerminalRenderAppExt,
    TerminalRenderSystems,
};

use super::DrawnPicture;

/// The pictures the page shows, each over its cells on the screen.
#[derive(Debug, Default, Clone, Resource)]
pub struct Shown(pub Vec<DrawnPicture>);

/// Which of the pictures shown are whole on the screen, as the render world
/// has worked it out of the frame it is about to present.
#[derive(Debug, Default, Resource)]
pub struct Uncovered {
    /// The screen they were last looked for on.
    screen: Rect,
    whole: Vec<DrawnPicture>,
    due: Vec<DrawnPicture>,
}

impl Uncovered {
    /// The screen the frame is as large as.
    #[must_use]
    pub const fn screen(&self) -> Rect {
        self.screen
    }

    /// The pictures that are whole.
    #[must_use]
    pub fn whole(&self) -> &[DrawnPicture] {
        &self.whole
    }

    /// The pictures that became whole with this frame, which are drawn after
    /// it: one that was already stays as it was drawn.
    #[must_use]
    pub fn due(&self) -> &[DrawnPicture] {
        &self.due
    }

    /// Takes which of `shown` are whole in `frame`. A frame of another size is
    /// presented on a cleared screen, so every picture is due again.
    fn see(&mut self, frame: &Buffer, shown: &[DrawnPicture]) {
        if self.screen != frame.area {
            self.screen = frame.area;
            self.whole.clear();
        }
        let whole = shown.iter().filter(|picture| picture.is_whole_in(frame));
        let whole: Vec<DrawnPicture> = whole.cloned().collect();
        self.due.clone_from(&whole);
        self.due.retain(|picture| !self.whole.contains(picture));
        self.whole = whole;
    }
}

/// Keeps [`Uncovered`] in the render world, for what draws the pictures after
/// each frame.
pub fn add_uncovered(app: &mut App) {
    app.add_extract_systems(extract_shown);
    app.sub_app_mut(TerminalRenderApp)
        .init_resource::<Shown>()
        .init_resource::<Uncovered>();
    // What post-processes the frame changes its cells, which are looked at here
    // as they were drawn.
    app.add_terminal_systems(
        TerminalRenderSystems::Composite,
        uncover
            .after(CompositeSystems::Merge)
            .before(CompositeSystems::PostProcess),
    );
}

fn extract_shown(shown: Extract<Res<Shown>>, mut taken: ResMut<Shown>) {
    if shown.is_changed() {
        taken.clone_from(&shown);
    }
}

/// Works [`Uncovered`] out of the frame.
fn uncover(frame: Res<FrameBuffer>, shown: Res<Shown>, mut uncovered: ResMut<Uncovered>) {
    uncovered.see(&frame.0, &shown.0);
}

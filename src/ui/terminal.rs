//! The reader in the terminal it was run from.

mod asking;
mod pictures;

use std::sync::Arc;
use std::time::Duration;

use crate::reader::{Book, Reader};
use bevy_app::{AppExit, PreUpdate, ScheduleRunnerPlugin};
use bevy_ecs::prelude::{IntoScheduleConfigs, ResMut, resource_changed};
use plurimus::backend::crossterm::CrosstermPlugin;
use plurimus::terminal::TerminalSize;

use crate::client::device::{gave_up_the_terminal, took_the_terminal, watch_panics};
use crate::ui::app::{Session, Threads, build};
use crate::ui::chrome::open::add_open_at_start;
use crate::ui::frames::say_first_in_terminal;
use crate::ui::reading::pictures::PictureSizes;
use crate::ui::terminal::pictures::add_pictures;

/// How often the loop ticks. An unchanged frame writes nothing, so this is
/// how often input is looked at rather than a redraw rate.
const FRAME: Duration = Duration::from_millis(16);

/// [`build`], plus the Open overlay over a session given no book, the
/// terminal it draws to and the loop that ticks it.
pub fn run(reader: Arc<Reader>, book: Option<Book>, threads: Threads, session: Session) -> AppExit {
    let mut app = build(reader, book, threads, session);
    add_open_at_start(&mut app);
    // Before the plugin, which reads every key, and the answer with them.
    let drawing = asking::asked();
    app.add_plugins((
        ScheduleRunnerPlugin::run_loop(FRAME),
        CrosstermPlugin::default(),
    ));
    if let Some(drawing) = drawing {
        add_pictures(&mut app, drawing);
    }
    app.add_systems(
        PreUpdate,
        fit_pictures.run_if(resource_changed::<TerminalSize>),
    );
    say_first_in_terminal(&mut app);
    // After the plugin, so that this hook wraps the one it installs.
    watch_panics();
    took_the_terminal();
    let exit = app.run();
    // The threads are put down after this returns, and what panics then
    // has no screen to be kept from.
    gave_up_the_terminal();
    exit
}

/// Lays pictures out by the terminal's cells, whose shape is its font's.
fn fit_pictures(mut sizes: ResMut<PictureSizes>) {
    if let Some(cell) = asking::cell_now() {
        PictureSizes::fit_cells(
            sizes.reborrow(),
            f32::from(cell.width),
            f32::from(cell.height),
        );
    }
}

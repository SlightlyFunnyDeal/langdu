//! The reader in the terminal it was run from.

use std::sync::Arc;
use std::time::Duration;

use crate::reader::{Book, Reader};
use bevy_app::{AppExit, ScheduleRunnerPlugin};
use plurimus::backend::crossterm::CrosstermPlugin;

use crate::client::device::{gave_up_the_terminal, took_the_terminal, watch_panics};
use crate::ui::app::{Session, Threads, build};
use crate::ui::chrome::open::add_open_at_start;
use crate::ui::frames::say_first_in_terminal;

/// How often the loop ticks. An unchanged frame writes nothing, so this is
/// how often input is looked at rather than a redraw rate.
const FRAME: Duration = Duration::from_millis(16);

/// [`build`], plus the Open overlay over a session given no book, the
/// terminal it draws to and the loop that ticks it.
pub fn run(reader: Arc<Reader>, book: Option<Book>, threads: Threads, session: Session) -> AppExit {
    let mut app = build(reader, book, threads, session);
    add_open_at_start(&mut app);
    app.add_plugins((
        ScheduleRunnerPlugin::run_loop(FRAME),
        CrosstermPlugin::default(),
    ));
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

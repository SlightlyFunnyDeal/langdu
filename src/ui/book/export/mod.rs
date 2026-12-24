//! Saving the open book as an EPUB with the audio and the English the
//! caches hold.
//!
//! What a key asks for and what does it are apart, the way a reading's
//! are: a whole novel's clips are gigabytes, so the command names the
//! files and a thread writes them. The frame loop opens nothing.
//!
//! A reader who quits mid-export leaves the partial file where it fell,
//! and the next export to the same place removes it.
//!
//! It is a task in the jobs, its note the clips opened out of those
//! located. Cancelling sets the task's stop, which the writer looks at
//! before each clip and on every write, so no archive is left, and what
//! was spoken stays in the cache.

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::client::device::outlived_here;
use crate::client::export::{Carrying, beside, carry, done_message};
use crate::client::wake;
use crate::epub::{Narrator, Written};
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};

use crate::common::command::{Args, Outcome};
use crate::ui::book::opened::Opened;
use crate::ui::chrome::toast::{Kind, Toasts};
use crate::ui::queue::tasks::{TaskId, TaskKind, TaskStatus, Tasks};
use crate::ui::voice::cache::{ClipCache, TranslationCache};
use rust_i18n::t;

/// What is said when a second export is asked for while one is running.
fn already() -> String {
    t!("export.already").into_owned()
}

/// What a session was started with that only an export needs.
#[derive(Debug, Resource)]
pub struct Exports {
    /// What read the book aloud.
    pub narrator: Narrator,
}

/// An export under way, whose presence is what refuses a second one.
///
/// The receiver is behind a `Mutex` because a resource must be `Sync` and
/// a channel's receiving half is not - the same thing the synthesis
/// thread's replies sit behind, for the same reason.
#[derive(Debug, Resource)]
pub struct Exporting {
    heard: Mutex<Receiver<Carried>>,
    to: PathBuf,
    task: TaskId,
}

/// What the thread says as it goes.
#[derive(Debug)]
pub enum Carried {
    /// This many located sentences have their clip, out of so many.
    Clips(usize, usize),
    /// The export is over, and this is how.
    Ended(Result<Written, String>),
}

#[cfg(test)]
impl Exporting {
    /// An export to `to` standing in flight and listed in `tasks`, heard
    /// from through whatever the returned end sends, with the stop its
    /// thread would look at.
    pub fn standing(
        to: &str,
        tasks: &mut Tasks,
    ) -> (
        Self,
        std::sync::mpsc::Sender<Carried>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        let (says, heard) = std::sync::mpsc::channel();
        let (task, stop) = tasks.start_stoppable(TaskKind::Export { to: to.into() });
        let exporting = Self {
            heard: Mutex::new(heard),
            to: PathBuf::from(to),
            task,
        };
        (exporting, says, stop)
    }
}

/// What the command reaches the book and the cache through.
#[derive(SystemParam)]
pub struct Export<'w, 's> {
    opened: Res<'w, Opened>,
    clips: Res<'w, ClipCache>,
    translations: Res<'w, TranslationCache>,
    exports: Res<'w, Exports>,
    running: Option<Res<'w, Exporting>>,
    tasks: ResMut<'w, Tasks>,
    commands: Commands<'w, 's>,
}

/// Writes the open book as an EPUB, with the clips the cache holds.
pub fn export_book(In(args): In<Args>, mut export: Export) -> Outcome {
    if export.running.is_some() {
        return Outcome::refused(already());
    }
    let book = export.opened.book();
    let to = match args.positional(0) {
        Some(named) => PathBuf::from(named),
        None => beside(export.opened.source(), book),
    };
    let carrying = Carrying::new(
        book.clone(),
        export.exports.narrator.clone(),
        &export.clips,
        &export.translations,
        to.clone(),
    );
    let (task, stop) = export
        .tasks
        .start_stoppable(TaskKind::Export { to: to.clone() });

    let (says, heard) = wake::channel();
    let spawned = std::thread::Builder::new()
        .name("langdu-export".to_owned())
        .spawn(move || {
            outlived_here();
            let told = |done, of| {
                let _ = says.send(Carried::Clips(done, of));
            };
            let ended = carry(carrying, &stop, told);
            let _ = says.send(Carried::Ended(ended));
        });
    if spawned.is_err() {
        export.tasks.end(task, TaskStatus::Failed);
        return Outcome::refused(t!("export.no-thread"));
    }
    export.commands.insert_resource(Exporting {
        heard: Mutex::new(heard),
        to,
        task,
    });
    Outcome::Done
}

/// Notes how far an export has got, and says what it carried once it
/// has; a cancelled export, its stop already set, is let go of.
pub fn settle_export(
    running: Option<Res<Exporting>>,
    mut tasks: ResMut<Tasks>,
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) {
    let Some(running) = running else {
        return;
    };
    if !tasks.is_running(running.task) {
        commands.remove_resource::<Exporting>();
        return;
    }
    let Some(ended) = heard_of(&running, &mut tasks) else {
        return;
    };
    let (kind, said, status) = match ended {
        Ok(written) => (
            Kind::Info,
            done_message(&running.to, &written),
            TaskStatus::Done,
        ),
        Err(said) => (Kind::Warning, said, TaskStatus::Failed),
    };
    tracing::info!(to = %running.to.display(), outcome = %said, "an export ended");
    tasks.end(running.task, status);
    toasts.tell(kind, said);
    commands.remove_resource::<Exporting>();
}

/// Notes the latest count of clips the thread has opened, and answers how
/// the export ended once it has: what it wrote, or what to say about why
/// not.
///
/// The tasks are reached through their handle so that they are marked
/// changed only where a clip was heard of, and once a frame however many
/// were, the board being rebuilt from them.
fn heard_of(running: &Exporting, tasks: &mut ResMut<Tasks>) -> Option<Result<Written, String>> {
    let Ok(heard) = running.heard.lock() else {
        return Some(Err(t!("export.interrupted").into_owned()));
    };
    let mut latest = None;
    let ended = loop {
        match heard.try_recv() {
            Ok(Carried::Clips(done, of)) => latest = Some((done, of)),
            Ok(Carried::Ended(ended)) => {
                break Some(ended.map_err(|why| t!("export.failed", reason = why).into_owned()));
            }
            Err(TryRecvError::Empty) => break None,
            // Only a panic hangs the thread up without a word, and saying
            // so beats leaving an export that looks as though it were
            // still running.
            Err(TryRecvError::Disconnected) => {
                break Some(Err(t!("export.interrupted").into_owned()));
            }
        }
    };
    if let Some((done, of)) = latest {
        tasks.note(running.task, format!("{done}/{of}"));
    }
    ended
}

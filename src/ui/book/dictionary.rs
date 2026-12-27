//! Importing a dictionary from inside the reader.
//!
//! A thread compiles it and writes it out staged, the way a page is fetched,
//! since a large one takes seconds. Keeping it - its name checked, its file
//! moved into place, its row listed - is done here once the thread answers,
//! against the list as it stands then: a list changed while it compiled is
//! not written over, and a cancelled import, let go of, keeps nothing.

use std::path::PathBuf;

use crate::client::shelf::apart::stage_picked;
use crate::client::shelf::{Added, Staged};
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use rust_i18n::t;

use crate::ui::chrome::toast::{Kind, Toasts};
use crate::ui::queue::tasks::{Answer, Heard, TaskKind, TaskStatus, Tasks};
use crate::ui::settings::Preferences;

/// An import in flight, until its thread is heard from or it is cancelled.
#[derive(Resource)]
pub struct ImportingDictionary {
    answer: Answer<Result<Staged, String>>,
}

#[cfg(test)]
impl ImportingDictionary {
    /// An import of `picked` standing in flight and listed in `tasks`,
    /// answered by whatever the returned end sends, which is what the
    /// thread would have done.
    pub fn standing(
        picked: PathBuf,
        tasks: &mut Tasks,
    ) -> (
        Self,
        std::sync::mpsc::Sender<Result<Staged, String>>,
        crate::ui::queue::tasks::TaskId,
    ) {
        let task = tasks.start(TaskKind::Dictionary { from: picked });
        let (answer, says) = Answer::standing(task);
        let importing = Self { answer };
        (importing, says, task)
    }
}

/// Starts compiling the dictionary the files `picked` belong to, called `name`
/// where one is given, into `dir`, as a task in the jobs.
///
/// # Errors
///
/// No thread could be started to compile it.
pub fn start_dictionary_import(
    picked: Vec<PathBuf>,
    name: Option<String>,
    dir: PathBuf,
    tasks: &mut Tasks,
    commands: &mut Commands,
) -> Result<(), String> {
    let task = tasks.start(TaskKind::Dictionary {
        from: picked.first().cloned().unwrap_or_default(),
    });
    let staging = async move { stage_picked(&picked, name.as_deref(), &dir).await };
    let spawned = Answer::spawn_async("langdu-dictionary-import", task, staging);
    let Ok(answer) = spawned else {
        tasks.end(task, TaskStatus::Failed);
        return Err(t!("dictionary-import.no-thread").into_owned());
    };
    commands.insert_resource(ImportingDictionary { answer });
    Ok(())
}

/// Keeps the compiled dictionary and says so, or says why it was not, once
/// its thread has answered; a cancelled import is let go of instead.
pub fn settle_dictionary(
    running: Option<Res<ImportingDictionary>>,
    (mut tasks, mut preferences): (ResMut<Tasks>, ResMut<Preferences>),
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) {
    let Some(running) = running else {
        return;
    };
    let kept = match running.answer.heard(&tasks) {
        Heard::Waiting => return,
        Heard::Cancelled => {
            commands.remove_resource::<ImportingDictionary>();
            return;
        }
        Heard::Answered(staged) => {
            staged.and_then(|staged| Preferences::import_dictionary(&mut preferences, staged, None))
        }
        Heard::Lost => Err(t!("dictionary-import.interrupted").into_owned()),
    };
    let (kind, said, ended) = told(kept);
    tasks.end(running.answer.task(), ended);
    toasts.tell(kind, said);
    commands.remove_resource::<ImportingDictionary>();
}

/// What the reader is told of an import that answered, and how its task
/// ended.
fn told(kept: Result<Added, String>) -> (Kind, String, TaskStatus) {
    match kept {
        Ok(added) => (
            Kind::Info,
            t!(
                "dictionary-import.imported",
                name = added.name,
                entries = added.entries,
                skipped = added.skipped
            )
            .into_owned(),
            TaskStatus::Done,
        ),
        Err(why) => (
            Kind::Warning,
            t!("dictionary-import.failed", reason = why).into_owned(),
            TaskStatus::Failed,
        ),
    }
}

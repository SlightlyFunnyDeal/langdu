//! What a reader asks of the queue: what to speak, what to hold, what to
//! take back, and in what order.
//!
//! Every one acts on what the jobs have chosen - the checked rows, or the
//! row under the cursor - so the same command reaches one job or five,
//! and the palette reaches them with the jobs closed. A task row
//! can only be cancelled: one-off work has no place in the queue to start,
//! hold or move, so the others act on the jobs chosen and refuse the rest.

use bevy_ecs::prelude::{Res, ResMut, World};
use bevy_ecs::system::{In, SystemParam};

use crate::client::settings::Setting;
use crate::common::command::argument::Move;
use crate::common::command::{Args, Outcome, spellings};
use crate::ui::book::opened::Opened;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::board::Picked;
use crate::ui::queue::jobs::{JobId, JobKind, Jobs};
use crate::ui::queue::kept::Kept;
use crate::ui::queue::queueing::{AutoQueue, Queue};
use crate::ui::queue::tasks::Tasks;
use crate::ui::settings::Preferences;
use crate::ui::voice::speech::Speech;
use crate::ui::voice::transport::Voice;
use rust_i18n::t;

/// What a command says when the board has chosen nothing to act on.
fn no_job() -> String {
    t!("jobs.no-selection").into_owned()
}

/// What starting, holding or moving a task row is refused with.
fn only_cancelled() -> String {
    t!("jobs.task-only-cancelled").into_owned()
}

/// Queues the chapter the reader has open, behind whatever is waiting.
pub fn queue_chapter(_: In<Args>, queue: Queue, kept: Kept) -> Outcome {
    queue_open_chapter(JobKind::Speak, queue, &kept)
}

/// The same, for its English.
pub fn translate_chapter(_: In<Args>, queue: Queue, kept: Kept) -> Outcome {
    queue_open_chapter(JobKind::Translate, queue, &kept)
}

/// Queues every chapter of the book, in reading order.
pub fn queue_book(_: In<Args>, queue: Queue, kept: Kept) -> Outcome {
    queue_whole_book(JobKind::Speak, queue, &kept)
}

/// The same, for its English.
pub fn translate_book(_: In<Args>, queue: Queue, kept: Kept) -> Outcome {
    queue_whole_book(JobKind::Translate, queue, &kept)
}

fn queue_open_chapter(kind: JobKind, mut queue: Queue, kept: &Kept) -> Outcome {
    let open = queue.open_chapter();
    queue.queue(open, kind);
    queue.revive_lapsed(open, kind, &kept.kept());
    Outcome::Done
}

fn queue_whole_book(kind: JobKind, mut queue: Queue, kept: &Kept) -> Outcome {
    for chapter in 0..queue.chapters() {
        queue.queue(chapter, kind);
        queue.revive_lapsed(chapter, kind, &kept.kept());
    }
    Outcome::Done
}

/// Does `act` to the chosen jobs, or says there are none, refusing any
/// task chosen with them.
///
/// What "the chosen jobs" means is the board's, so every command that acts
/// on them is this line and a method name.
fn to_chosen(chosen: &Picked, jobs: &mut Jobs, act: impl FnOnce(&mut Jobs, &[JobId])) -> Outcome {
    let picked = chosen.jobs(jobs);
    let has_task = chosen.has_task();
    if picked.is_empty() && !has_task {
        return Outcome::refused(no_job());
    }
    if !picked.is_empty() {
        act(jobs, &picked);
    }
    if has_task {
        Outcome::refused(only_cancelled())
    } else {
        Outcome::Done
    }
}

/// Puts the chosen jobs back to work, asking again for what they gave up
/// on: a reader who has read the `未成` count and pressed start has asked
/// for those sentences too.
pub fn start_jobs(_: In<Args>, chosen: Res<Picked>, mut jobs: ResMut<Jobs>) -> Outcome {
    to_chosen(&chosen, &mut jobs, |jobs, picked| {
        for id in picked {
            jobs.retry(*id);
        }
    })
}

/// Holds the chosen jobs where they stand.
///
/// The pass in flight is left to finish: it costs at most about its longest
/// sentence, and what it has spoken is worth keeping. Taking a job back
/// outright is what cancel is for.
pub fn pause_jobs(_: In<Args>, chosen: Res<Picked>, mut jobs: ResMut<Jobs>) -> Outcome {
    to_chosen(&chosen, &mut jobs, |jobs, picked| {
        for id in picked {
            jobs.pause(*id);
        }
    })
}

/// Everything a cancel reaches beyond the queue itself.
#[derive(SystemParam)]
pub struct Cancelling<'w> {
    jobs: ResMut<'w, Jobs>,
    tasks: ResMut<'w, Tasks>,
    confirm: ResMut<'w, Confirm>,
    speech: Res<'w, Speech>,
    opened: Res<'w, Opened>,
    toasts: ResMut<'w, Toasts>,
}

/// Takes the chosen jobs out of the queue.
///
/// A job that owns the pass in flight has it given up on there and then,
/// rather than at the end of what the reader just cancelled; the job
/// speaking the chapter being read aloud stops the reading with it, since
/// cancelling means stop making and stop consuming - a reading left to run
/// out of clips would go quiet with no word about why. That one is asked
/// about first; a task chosen with it is cancelled at once, stopping
/// nothing the reader hears.
pub fn cancel_jobs(
    _: In<Args>,
    chosen: Res<Picked>,
    mut cancelling: Cancelling,
    mut voice: Voice,
) -> Outcome {
    let picked = chosen.jobs(&cancelling.jobs);
    let tasks = chosen.tasks();
    if picked.is_empty() && tasks.is_empty() {
        return Outcome::refused(no_job());
    }
    for id in tasks {
        cancelling.tasks.cancel(id);
    }
    if !cancelling.stops_the_reading(&picked, &voice) {
        cancelling.cancel(&picked, &mut voice);
        return Outcome::Done;
    }
    cancelling.confirm.ask(
        t!("confirm.cancel-reading.title"),
        t!("confirm.cancel-reading.message"),
        t!("confirm.cancel-reading.primary"),
        move |world: &mut World| {
            if let Err(error) = world.run_system_cached_with(cancel_confirmed, picked) {
                tracing::error!(%error, "cancelling the jobs did not run");
            }
        },
    );
    Outcome::Done
}

/// Cancels `picked` once stopping the reading with them has been
/// confirmed.
fn cancel_confirmed(In(picked): In<Vec<JobId>>, mut cancelling: Cancelling, mut voice: Voice) {
    cancelling.cancel(&picked, &mut voice);
}

impl Cancelling<'_> {
    /// Whether cancelling `picked` takes away what is being read aloud:
    /// the job speaking the chapter open, rather than any for it, since
    /// taking its English back leaves the voice every clip it had.
    fn stops_the_reading(&self, picked: &[JobId], voice: &Voice) -> bool {
        let open = self.opened.index();
        voice.reading_from().is_some()
            && picked.iter().any(|id| {
                self.jobs
                    .job(*id)
                    .is_some_and(|job| job.chapter() == Some(open) && job.kind() == JobKind::Speak)
            })
    }

    fn cancel(&mut self, picked: &[JobId], voice: &mut Voice) {
        let stops_the_reading = self.stops_the_reading(picked, voice);
        for id in picked {
            if self.jobs.running() == Some(*id) {
                self.speech.abandon_pass();
            }
            self.jobs.cancel(*id);
        }
        if stops_the_reading {
            voice.stop();
            self.toasts.say(t!("jobs.reading-cancelled"));
        }
    }
}

/// Moves the chosen jobs one place through the queue.
pub fn move_jobs(In(args): In<Args>, chosen: Res<Picked>, mut jobs: ResMut<Jobs>) -> Outcome {
    let offered = spellings(&Move::SPELLINGS);
    let Some(written) = args.positional(0) else {
        return Outcome::refused(t!("jobs.move-which-way", offered = offered));
    };
    let Some(moved) = Move::named(written) else {
        return Outcome::refused(t!(
            "jobs.no-such-shift",
            written = written,
            offered = offered
        ));
    };
    to_chosen(&chosen, &mut jobs, |jobs, picked| {
        jobs.shift(picked, moved == Move::Up);
    })
}

/// Turns following a reading on or off.
pub fn toggle_auto_queue(
    _: In<Args>,
    mut auto: ResMut<AutoQueue>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    let is_on = auto.toggled();
    toasts.say(if is_on {
        t!("jobs.auto-queue.on")
    } else {
        t!("jobs.auto-queue.off")
    });
    Outcome::Done
}

/// Turns translating what is read aloud on or off.
pub fn toggle_auto_translate(
    _: In<Args>,
    mut preferences: ResMut<Preferences>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    let is_on = !preferences.settings().auto_translate;
    match preferences.change(&Setting::AutoTranslate(is_on)) {
        Ok(()) if is_on => toasts.say(t!("jobs.auto-translate.on")),
        Ok(()) => toasts.say(t!("jobs.auto-translate.off")),
        Err(why) => toasts.warn(why),
    }
    Outcome::Done
}

#[cfg(test)]
mod tests;

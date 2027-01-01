//! Working the queue: which job the voice speaks next, and what follows a
//! reading into the chapter after it.
//!
//! One system asks the voice for anything, and it asks only for what the
//! queue holds. A pass is settled where the next one is composed, since
//! both happen at the same moment - the thread going idle - and what the
//! pass failed to bring back is what the job has to be told about.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Local, Res, ResMut};
use bevy_ecs::system::SystemParam;
use rust_i18n::t;

use crate::ui::book::opened::Opened;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::JobKind;
use crate::ui::queue::kept::Kept;
use crate::ui::queue::queueing::{AutoQueue, Queue, is_translating};
use crate::ui::settings::Preferences;
use crate::ui::voice::cache::Caches;
use crate::ui::voice::speech::Speech;
use crate::ui::voice::transport::Transport;

/// Asks the voice for the next batch the queue owes, and settles the pass
/// that has just ended.
pub fn drive_jobs(
    mut caches: Caches,
    transport: Res<Transport>,
    mut speech: ResMut<Speech>,
    mut queue: Queue,
    mut toasts: ResMut<Toasts>,
) {
    // Asked before it is taken: taking marks the voice changed, and the
    // hint row is rebuilt from that.
    if speech.has_trouble()
        && let Some(trouble) = speech.take_trouble()
    {
        toasts.warn(trouble);
    }
    // One warning for every job a model fails at once: a voice that cannot
    // load fails each saved article still to be spoken.
    let kept = caches.kept();
    let failed = queue.fail_unanswerable(speech.state(), speech.translator(), &kept);
    if let Some((first, rest)) = failed.split_first() {
        toasts.warn(match rest.len() {
            0 => t!("jobs.failed", title = first),
            more => t!("jobs.failed-more", title = first, more = more),
        });
    }
    if !speech.is_idle() {
        return;
    }
    // Another langdu may have made some of it since, and what is there need
    // not be asked for.
    if speech.is_serving()
        && let Some((_, batch)) = queue.next_batch(&kept, &transport, speech.batch())
        && kept.is_behind(&batch)
    {
        caches.catch_up();
    }
    let kept = caches.kept();
    // Whether or not there is a voice: what is kept already needs none.
    for title in queue.settle(&kept) {
        toasts.say(t!("jobs.done", title = title));
    }
    if !speech.is_serving() {
        return;
    }
    let Some((id, batch)) = queue.next_batch(&kept, &transport, speech.batch()) else {
        return;
    };
    let asked = speech.ask(batch);
    if !asked.is_empty() {
        queue.started(id, asked);
    }
}

/// What a reading is followed by: how far, and whether in English too.
#[derive(SystemParam)]
pub struct Following<'w, 's> {
    auto: Res<'w, AutoQueue>,
    preferences: Res<'w, Preferences>,
    speech: Res<'w, Speech>,
    /// What the reading last had asked for: the chapter it was in, the one
    /// after it if that was followed, and whether in English too.
    asked: Local<'s, Option<(usize, Option<usize>, bool)>>,
}

/// Keeps a reading supplied: the chapter being read aloud always has a job,
/// and the chapter after it too while the queue is following.
///
/// The first half is not optional, whatever the reader asked for. A reading
/// carries itself across a chapter boundary, so a chapter reached that way
/// was never asked for by hand - and without a job for it the voice waits
/// on a clip nothing will ever ask for, silently and for good. Queueing is
/// all it does: a job the reader has held stays held, since holding it was
/// deliberate and the screen says so. One that was done and has lost clips
/// since, as after a voice switch, is put back to work, for the same reason.
///
/// The second half is what `--no-auto-queue` turns off, and it follows only
/// one chapter: a reader browsing a novel has not asked for hours of
/// synthesis, and following further would be that in all but name. While
/// `auto_translate` is on, both chapters are translated, and the voices go
/// ahead of all of the English, so that a chapter boundary never waits on it.
///
/// All but the voice of the chapter being read is asked for once for each
/// chapter the reading comes to. Taking such a job back does not stop the
/// reading, and asked for every frame it would be back on the next.
pub fn follow_reading(
    mut following: Following,
    kept: Kept,
    transport: Res<Transport>,
    opened: Res<Opened>,
    mut queue: Queue,
) {
    if !transport.is_reading() {
        *following.asked = None;
        return;
    }
    // Walking a whole chapter's sentences, so asked only as one of these moves.
    let is_moved =
        kept.has_changed(JobKind::Speak) || opened.is_changed() || transport.is_changed();
    let open = opened.index();
    let next =
        (open.checked_add(1)).filter(|next| following.auto.is_on() && *next < queue.chapters());
    let supplied = [Some(open), next].into_iter().flatten();
    let is_translating = is_translating(&following.preferences, &following.speech);
    let asking = Some((open, next, is_translating));
    let is_asked = *following.asked == asking;
    *following.asked = asking;
    for chapter in supplied.clone() {
        let is_due = chapter == open || !is_asked;
        if is_due && is_translating {
            queue.queue_voice(chapter);
        } else if is_due {
            queue.queue(chapter, JobKind::Speak);
        }
        if is_moved {
            queue.revive_lapsed(chapter, JobKind::Speak, &kept.kept());
        }
    }
    if is_asked || !is_translating {
        return;
    }
    for chapter in supplied {
        queue.queue(chapter, JobKind::Translate);
        queue.revive_lapsed(chapter, JobKind::Translate, &kept.kept());
    }
}

#[cfg(test)]
mod tests;

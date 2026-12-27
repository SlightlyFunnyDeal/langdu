//! What an article saved to read later is prepared with - its voice, and its
//! English while what is read aloud is translated too - and how many are
//! prepared at once without being asked for.

use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::system::SystemParam;

use crate::client::news::Saved;
use crate::ui::queue::jobs::{Job, JobKind, Jobs};
use crate::ui::queue::kept::Kept;
use crate::ui::queue::queueing::is_translating;
use crate::ui::reading::welcome::Equipment;
use crate::ui::settings::{Preferences, Screen};
use crate::ui::voice::speech::Speech;

/// How many saved articles are worked at once that the reader did not ask
/// for one by one: enough for an evening's reading, where a long list read at
/// start-up, or spoken anew in another voice, would be hours of work.
const PREPARED: usize = 5;

/// What preparing a saved article reaches.
#[derive(SystemParam)]
pub struct Preparing<'w> {
    /// What there is already.
    pub kept: Kept<'w>,
    /// What is queued.
    pub jobs: ResMut<'w, Jobs>,
    preferences: Res<'w, Preferences>,
    speech: Res<'w, Speech>,
    equipment: Res<'w, Equipment>,
}

impl Preparing<'_> {
    /// Whether anything is prepared here. A page of a browser forgets what
    /// was spoken when it closes, and would speak every article again at
    /// each visit.
    pub fn is_of_use(&self) -> bool {
        self.preferences.screen() != Screen::Page
    }

    /// Whether every one of `sentences` has its `kind`.
    pub fn is_whole(&self, kind: JobKind, sentences: &[String]) -> bool {
        let kept = self.kept.kept();
        sentences.iter().all(|sentence| kept.holds(kind, sentence))
    }

    fn is_wanted(&self, kind: JobKind) -> bool {
        match kind {
            // Looked for in its files, since at start-up it is still loading.
            JobKind::Speak => self.equipment.voice.lacking().is_none(),
            JobKind::Translate => is_translating(&self.preferences, &self.speech),
        }
    }

    /// Whether the article saved from `url` can be worked unasked: it is
    /// already, or fewer than [`PREPARED`] are.
    pub fn has_room_for(&self, url: &str) -> bool {
        let under_way = self.jobs.saved_under_way();
        under_way.contains(url) || under_way.len() < PREPARED
    }

    /// Queues whatever the article saved from `url` is short of and has no
    /// job for, answering with the first of it.
    pub fn prepare(&mut self, url: &str, title: &str, sentences: &[String]) -> Option<JobKind> {
        let mut first = None;
        for kind in JobKind::ALL {
            if self.is_wanted(kind)
                && self.jobs.saved(url, kind).is_none()
                && !self.is_whole(kind, sentences)
            {
                self.jobs.queue_saved(url, kind, title, sentences.to_vec());
                first = first.or(Some(kind));
            }
        }
        first
    }

    /// Puts `kind` of `article` back to work where some of what it had is
    /// gone: its job where that was done, or a new one where it `was_whole`
    /// and has none. Where `kind` is not wanted, or there is no room, its
    /// finished job goes, so that asking for the article by hand finds it
    /// short and with no job.
    pub fn renew(&mut self, article: &Saved, kind: JobKind, sentences: &[String], was_whole: bool) {
        let job = self.jobs.saved(&article.url, kind);
        if !job.map_or(was_whole, |job| job.has_lapsed(&self.kept.kept())) {
            return;
        }
        let lapsed = job.map(Job::id);
        let is_worked = self.is_wanted(kind) && self.has_room_for(&article.url);
        match lapsed {
            Some(id) if is_worked => self.jobs.revive(id),
            Some(id) => self.jobs.cancel(id),
            None if is_worked => {
                (self.jobs).queue_saved(&article.url, kind, &article.title, sentences.to_vec());
            }
            None => {}
        }
    }
}

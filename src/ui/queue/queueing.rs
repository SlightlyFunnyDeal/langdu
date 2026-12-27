//! How the app reaches the queue, and whether the queue follows a reading.
//!
//! A job speaks a chapter, and a chapter's sentences have to be found
//! through the book the reader has open - so `Queue` is the two together,
//! and it is what everything above the model asks. What a reader asks of
//! it is the jobs board's, beside the rows those asks act on.

use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;

use crate::client::queue::jobs::{Lead, Stopped};
use crate::client::queue::kept::Kept;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::command::state::Available;

use crate::common::batch::Batch;
use crate::ui::queue::jobs::{Job, JobId, JobKind, Jobs};
use crate::ui::reading::navigate::Focused;
use crate::ui::settings::Preferences;
use crate::ui::voice::speech::{Speech, TranslatorState, VoiceState};
use crate::ui::voice::transport::Transport;

/// Whether the queue follows a reading of its own accord.
#[derive(Debug, Resource)]
pub struct AutoQueue(bool);

impl AutoQueue {
    /// A queue that follows the reading, or one that does not.
    pub const fn new(is_on: bool) -> Self {
        Self(is_on)
    }

    /// Whether it is on.
    pub const fn is_on(&self) -> bool {
        self.0
    }

    /// Turns it the other way, answering with what it now is.
    pub const fn toggled(&mut self) -> bool {
        self.0 = !self.0;
        self.0
    }
}

/// Whether what is read aloud is translated too, unasked: the reader wants it,
/// and there is something to translate with.
pub fn is_translating(preferences: &Preferences, speech: &Speech) -> bool {
    preferences.settings().auto_translate && speech.translator().is_usable()
}

/// The queue, the book it works, where in it the reader stands, and what there
/// is to ask.
///
/// A chapter's sentences have to be found through the book, and which of
/// them a pass leads with has to be found through the reader, so all three
/// travel together as what everything above the model asks.
#[derive(SystemParam)]
pub struct Queue<'w> {
    jobs: ResMut<'w, Jobs>,
    opened: Res<'w, Opened>,
    focused: Focused<'w>,
    available: Res<'w, Available>,
}

impl Queue<'_> {
    /// Whether there is anything to ask for `kind`. A chapter asked of a voice
    /// that is not there can only fail, and would say so over a saved book
    /// playing its own audio.
    fn can_ask(&self, kind: JobKind) -> bool {
        kind != JobKind::Speak || self.available.has_voice
    }

    /// Settles the pass that has just ended, and answers with what became
    /// finished under it: what a job was asked for and did not bring back
    /// is what it stumbled on, and a job with nothing left to speak is
    /// done.
    ///
    /// Answers with nothing where there is no news, without taking the
    /// queue mutably. The borrow is what marks the resource changed, and
    /// this is asked on every frame the voice is idle - which is most of
    /// them - so taking it here would rebuild the jobs board sixty times a
    /// second over a queue that had not moved.
    pub fn settle(&mut self, kept: &Kept) -> Vec<String> {
        if !self.jobs.has_news(kept) {
            return Vec::new();
        }
        self.jobs.settle_pass(kept)
    }

    /// The batch to ask for next and the job it belongs to, at most `width`
    /// rows of it.
    ///
    /// A job for the chapter the reader has open leads with the sentence
    /// in hand - where the voice stands while a reading is under way, and
    /// the focus otherwise - so that neither a listener who has jumped nor
    /// a reader who has just opened the pane is queued behind the walk from
    /// the top. The indices agree because a job splits the chapter with the
    /// same splitter the document was read with.
    pub fn next_batch(
        &self,
        kept: &Kept,
        transport: &Transport,
        width: usize,
    ) -> Option<(JobId, Batch)> {
        let lead = Lead {
            open: self.opened.index(),
            is_reading: transport.is_reading(),
            in_hand: transport.sentence_in_hand(&self.focused).unwrap_or(0),
        };
        self.jobs.next_batch(kept, Some(lead), width)
    }

    /// Marks `id` as the job the pass in flight belongs to.
    pub fn started(&mut self, id: JobId, asked: Vec<String>) {
        self.jobs.started(id, asked);
    }

    /// Asks for `kind` of `chapter` ahead of everything else, waking a job
    /// of its own that had stopped.
    pub fn want(&mut self, chapter: usize, kind: JobKind) {
        if !self.can_ask(kind) || self.jobs.wake(chapter, kind) {
            return;
        }
        let Some((title, text)) = self.chapter(chapter) else {
            return;
        };
        self.jobs.want(chapter, kind, &title, &text);
    }

    /// Asks for `kind` of `chapter` behind whatever is queued, unless it is
    /// queued.
    ///
    /// Asked before the chapter is fetched, since fetching copies the whole
    /// of it and this runs every frame a reading is under way.
    pub fn queue(&mut self, chapter: usize, kind: JobKind) {
        if !self.can_ask(kind) || self.jobs.for_chapter(chapter, kind).is_some() {
            return;
        }
        let Some((title, text)) = self.chapter(chapter) else {
            return;
        };
        self.jobs.queue(chapter, kind, &title, &text);
    }

    /// Asks for the voice of `chapter` right behind the open chapter's, ahead
    /// of any English, unless it is queued. Asked every frame, as
    /// [`Queue::queue`] is.
    pub fn queue_voice(&mut self, chapter: usize) {
        let kind = JobKind::Speak;
        if !self.can_ask(kind) || self.jobs.for_chapter(chapter, kind).is_some() {
            return;
        }
        let Some((title, text)) = self.chapter(chapter) else {
            return;
        };
        let read = self.opened.index();
        self.jobs.queue_voice_behind(read, chapter, &title, &text);
    }

    /// Puts the job for `kind` of `chapter` back to work where it was done
    /// and `kept` has lost some of what it finished on.
    ///
    /// Asked where a chapter is wanted again and not as the clips go: after
    /// a voice switch every finished chapter of a book would otherwise be
    /// made again, the ones already read before the next.
    pub fn revive_lapsed(&mut self, chapter: usize, kind: JobKind, kept: &Kept) {
        if !self.can_ask(kind) {
            return;
        }
        let lapsed = (self.jobs.for_chapter(chapter, kind)).filter(|job| job.has_lapsed(kept));
        if let Some(id) = lapsed.map(Job::id) {
            self.jobs.revive(id);
        }
    }

    /// Which chapter the reader has open.
    pub fn open_chapter(&self) -> usize {
        self.opened.index()
    }

    /// Asks for the chapter the reader has open, ahead of everything.
    pub fn want_open_chapter(&mut self, kind: JobKind) {
        self.want(self.opened.index(), kind);
    }

    /// Stops every job whose model is gone, answering with what each was
    /// called - and taking the queue mutably only when there is one, for the
    /// reason [`Queue::settle`] gives.
    pub fn stop_unanswerable(
        &mut self,
        voice: &VoiceState,
        translator: &TranslatorState,
        kept: &Kept,
    ) -> Stopped {
        if !self.jobs.has_unanswerable(voice, translator) {
            return Stopped::default();
        }
        self.jobs.stop_unanswerable(voice, translator, kept)
    }

    /// How many chapters there are to ask for.
    pub fn chapters(&self) -> usize {
        self.opened.count()
    }

    /// What a chapter is called and what it says.
    fn chapter(&self, chapter: usize) -> Option<(String, String)> {
        let text = self.opened.chapter_text(chapter)?;
        Some((
            self.opened.chapter_title(chapter).into_owned(),
            text.to_owned(),
        ))
    }
}

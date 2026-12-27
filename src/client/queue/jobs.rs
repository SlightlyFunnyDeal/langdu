//! What the models have been asked for: a queue of chapters to work, the
//! open book's or an article saved for later.
//!
//! Nothing is spoken or translated unasked. A job is one chapter's
//! sentences and the kind of answer wanted for them, and the queue is the
//! only thing that asks the thread for anything, so what the device is
//! doing is something the reader put there and can see, pause, reorder, or
//! take back.
//!
//! The sentences are owned rather than borrowed from the open chapter,
//! which is what lets a job speak a chapter nobody is reading - the whole
//! point of queueing a book. They are the cache's own keys, so a job needs
//! no dictionary and asks nothing of the segmenter.
//!
//! A chapter may hold one job of each kind: they are separate work, they
//! finish at different times, and a reader who wants one has not asked for
//! the other.

use std::collections::HashSet;

use crate::common::batch::Batch;

use crate::client::queue::job::sentences_of;
pub use crate::client::queue::job::{Belongs, Job, JobId, JobKind, JobStatus};
use crate::client::queue::kept::Kept;
use crate::client::voice::{TranslatorState, VoiceState};

/// Where a reading stands, which the next pass leads with.
#[derive(Debug, Clone, Copy)]
pub struct Lead {
    /// The chapter open in front of the reader.
    pub open: usize,
    /// Whether it is being read aloud, which puts its job first.
    pub is_reading: bool,
    /// The sentence in hand within it, which its batch starts from.
    pub in_hand: usize,
}

/// What became of the jobs whose model is gone, by what each was called.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Stopped {
    /// Those with nothing left to answer for.
    pub finished: Vec<String>,
    /// Those the model will never answer.
    pub failed: Vec<String>,
}

/// The queue, in the order it will be worked.
#[derive(Debug, Default)]
pub struct Jobs {
    queue: Vec<Job>,
    next: u64,
    /// The job the pass in flight belongs to, and what that pass was asked
    /// for. What the cache lacks when it ends is what did not come back.
    running: Option<(JobId, Vec<String>)>,
}

impl Jobs {
    /// The jobs, in queue order.
    #[must_use]
    pub fn rows(&self) -> &[Job] {
        &self.queue
    }

    /// The job asking for `kind` of `chapter`, if the queue holds one.
    #[must_use]
    pub fn for_chapter(&self, chapter: usize, kind: JobKind) -> Option<&Job> {
        self.queue
            .iter()
            .find(|job| job.chapter() == Some(chapter) && job.kind == kind)
    }

    /// Whether the queue would work `kind` of `chapter` if it reached it,
    /// which is what something waiting on an answer wants to know: a job
    /// held or given up on will never bring one.
    #[must_use]
    pub fn is_working(&self, chapter: usize, kind: JobKind) -> bool {
        self.for_chapter(chapter, kind)
            .is_some_and(|job| job.status.is_runnable())
    }

    fn at(&mut self, chapter: usize, kind: JobKind) -> Option<&mut Job> {
        self.queue
            .iter_mut()
            .find(|job| job.chapter() == Some(chapter) && job.kind == kind)
    }

    /// The job named, if it is still queued.
    #[must_use]
    pub fn job(&self, id: JobId) -> Option<&Job> {
        self.queue.iter().find(|job| job.id == id)
    }

    fn job_mut(&mut self, id: JobId) -> Option<&mut Job> {
        self.queue.iter_mut().find(|job| job.id == id)
    }

    /// Queues `chapter` behind the open book's work already waiting, but
    /// ahead of any saved article's, doing nothing if it is already
    /// queued however it stands.
    ///
    /// This is what asking for a chapter means: a reader who queues a book
    /// is not un-pausing what they paused inside it. An article saved for
    /// later waits behind the book being read, so its next chapter is ready
    /// at the boundary.
    pub fn queue(&mut self, chapter: usize, kind: JobKind, title: &str, text: &str) {
        if self.for_chapter(chapter, kind).is_some() {
            return;
        }
        let job = self.build(Belongs::Chapter(chapter), kind, title, sentences_of(text));
        let first_saved = self.queue.iter().position(|job| job.saved_from().is_some());
        self.queue
            .insert(first_saved.unwrap_or(self.queue.len()), job);
    }

    /// Queues the voice of `chapter` right behind that of `read`, the chapter
    /// being read aloud, or first where that has none, doing nothing if it is
    /// already queued.
    ///
    /// For a reading whose English is made as it goes: behind the English
    /// asked for so far, the voice would be late to the next chapter.
    pub fn queue_voice_behind(&mut self, read: usize, chapter: usize, title: &str, text: &str) {
        if self.for_chapter(chapter, JobKind::Speak).is_some() {
            return;
        }
        let sentences = sentences_of(text);
        let job = self.build(Belongs::Chapter(chapter), JobKind::Speak, title, sentences);
        let read = self
            .queue
            .iter()
            .position(|job| job.chapter() == Some(read) && job.kind == JobKind::Speak);
        self.queue.insert(read.map_or(0, |at| at + 1), job);
    }

    /// Queues `kind` of the article saved from `url`, its `sentences` as
    /// [`sentences_of`] cuts them, behind whatever is already waiting, doing
    /// nothing if it is already queued.
    ///
    /// Every saved article's voice goes before any one's English, however
    /// late it is asked for: a voice thread that holds one model at a time
    /// then changes models once, not once an article.
    pub fn queue_saved(&mut self, url: &str, kind: JobKind, title: &str, sentences: Vec<String>) {
        if self.saved(url, kind).is_some() {
            return;
        }
        let job = self.build(Belongs::Saved(url.to_owned()), kind, title, sentences);
        let at = self.queue.iter().position(|queued| {
            kind == JobKind::Speak
                && queued.kind == JobKind::Translate
                && queued.saved_from().is_some()
        });
        self.queue.insert(at.unwrap_or(self.queue.len()), job);
    }

    /// The job for `kind` of the article saved from `url`, if the queue
    /// holds one.
    #[must_use]
    pub fn saved(&self, url: &str, kind: JobKind) -> Option<&Job> {
        self.queue
            .iter()
            .find(|job| job.saved_from() == Some(url) && job.kind == kind)
    }

    /// Takes every job for the article saved from `url` out of the queue.
    pub fn cancel_saved(&mut self, url: &str) {
        self.keep_only(|job| job.saved_from() != Some(url));
    }

    /// The addresses of the saved articles with a job still to be worked.
    #[must_use]
    pub fn saved_under_way(&self) -> HashSet<&str> {
        self.queue
            .iter()
            .filter(|job| job.status.is_runnable())
            .filter_map(Job::saved_from)
            .collect()
    }

    /// Asks again for the English of `sentence`, doing nothing where that is
    /// under way. One the reader held, or that failed, gives way to the new.
    pub fn retranslate(&mut self, sentence: &str) {
        if self.is_retranslating(sentence) {
            return;
        }
        self.keep_only(|job| !job.is_again_of(sentence));
        let sentences = vec![sentence.to_owned()];
        let job = self.build(Belongs::Sentence, JobKind::Translate, sentence, sentences);
        self.queue.insert(0, job);
    }

    /// Whether the English of `sentence` is being asked for again.
    #[must_use]
    pub fn is_retranslating(&self, sentence: &str) -> bool {
        self.queue
            .iter()
            .any(|job| job.status.is_runnable() && job.is_again_of(sentence))
    }

    /// Queues `chapter` in front of everything, and puts a job that had
    /// stopped back to work.
    ///
    /// What pressing play means: the reader is waiting on this chapter, so
    /// it outranks bulk work and outranks a pause that was about bulk work.
    pub fn want(&mut self, chapter: usize, kind: JobKind, title: &str, text: &str) {
        if self.wake(chapter, kind) {
            return;
        }
        let job = self.build(Belongs::Chapter(chapter), kind, title, sentences_of(text));
        self.queue.insert(0, job);
    }

    /// Puts the job for `chapter` back to work if there is one, answering
    /// with whether there was.
    ///
    /// Asked before a chapter is fetched, since fetching copies the whole
    /// of it.
    pub fn wake(&mut self, chapter: usize, kind: JobKind) -> bool {
        let Some(job) = self.at(chapter, kind) else {
            return false;
        };
        if job.is_worth_waking() {
            job.revive();
        }
        true
    }

    fn build(
        &mut self,
        belongs: Belongs,
        kind: JobKind,
        title: &str,
        sentences: Vec<String>,
    ) -> Job {
        let id = JobId(self.next);
        self.next += 1;
        Job::new(id, belongs, kind, title, sentences)
    }

    /// Settles the pass that has just ended: what it was asked for and did
    /// not bring back is what the job stumbled on. A sentence asked for again
    /// is asked for once: its job goes with its pass, and where that brought
    /// nothing the sentence keeps the English it had.
    fn settle(&mut self, kept: &Kept<'_>) {
        let Some((id, asked)) = self.running.take() else {
            return;
        };
        let Some(job) = self.job_mut(id) else {
            return;
        };
        if job.is_again() {
            self.cancel(id);
            return;
        }
        let kind = job.kind;
        for sentence in asked {
            if !kept.holds(kind, &sentence) {
                job.missed(&sentence);
            }
        }
        if job.status == JobStatus::Running {
            job.status = JobStatus::Waiting;
        }
    }

    /// Marks every job with nothing left to answer for as done, answering
    /// with what each was called.
    fn finish_what_is_answered(&mut self, kept: &Kept<'_>) -> Vec<String> {
        let mut finished = Vec::new();
        for job in &mut self.queue {
            if job.status.is_runnable() && job.unanswered_count(kept) == 0 {
                job.status = JobStatus::Done;
                finished.push(job.title.clone());
            }
        }
        finished
    }

    /// Marks `id` as the job the pass in flight belongs to.
    pub fn started(&mut self, id: JobId, asked: Vec<String>) {
        self.running = Some((id, asked));
        if let Some(job) = self.job_mut(id) {
            job.status = JobStatus::Running;
        }
    }

    /// Lets go of the pass in flight without settling it, the job that owned
    /// it put back to waiting: a pass given up on because the voice changed
    /// stumbled on nothing, and holding it against the job would count the
    /// switch as a sentence the voice could not say.
    pub fn interrupt(&mut self) {
        let Some((id, _)) = self.running.take() else {
            return;
        };
        if let Some(job) = self.job_mut(id)
            && job.status == JobStatus::Running
        {
            job.status = JobStatus::Waiting;
        }
    }

    /// Settles the pass that has just ended, if a job owned one, and names
    /// the jobs that have nothing left to answer for - with or without a
    /// pass, since a chapter the cache already answers for needs none.
    pub fn settle_pass(&mut self, kept: &Kept<'_>) -> Vec<String> {
        self.settle(kept);
        self.finish_what_is_answered(kept)
    }

    /// Whether [`Jobs::settle_pass`] would do anything: a pass is in flight,
    /// or some job that would run has nothing left to ask.
    #[must_use]
    pub fn has_news(&self, kept: &Kept<'_>) -> bool {
        self.running.is_some()
            || self
                .queue
                .iter()
                .any(|job| job.status.is_runnable() && job.unanswered(kept).next().is_none())
    }

    /// Whether some job would run whose model is gone, which
    /// [`Jobs::stop_unanswerable`] stops.
    #[must_use]
    pub fn has_unanswerable(&self, voice: &VoiceState, translator: &TranslatorState) -> bool {
        self.queue
            .iter()
            .any(|job| job.is_unanswerable(voice, translator))
    }

    /// Stops every job whose model is gone, and names them: those speaking
    /// once the voice has gone, and those translating once there is no
    /// translator to ask. One that `kept` already answers for, as a saved book
    /// does with its own audio, is done; any other fails. A job that says so is
    /// more use than a queue that looks as though it were still working - or
    /// one that stands in front of the work that can still be done.
    pub fn stop_unanswerable(
        &mut self,
        voice: &VoiceState,
        translator: &TranslatorState,
        kept: &Kept<'_>,
    ) -> Stopped {
        let mut stopped = Stopped::default();
        for job in &mut self.queue {
            if !job.is_unanswerable(voice, translator) {
                continue;
            }
            let (status, named) = if job.unanswered(kept).next().is_none() {
                (JobStatus::Done, &mut stopped.finished)
            } else {
                (JobStatus::Failed, &mut stopped.failed)
            };
            named.push(job.title.clone());
            job.status = status;
        }
        stopped
    }

    /// The job owed the next pass, and the batch it asks for at most `width`
    /// rows wide: led by where the reading stands, when there is one.
    ///
    /// A sentence whose English is asked for again goes before anything: it
    /// is one row, and the reader is looking at it. Then the reading, because
    /// a listener on chapter three must not wait behind a book queued from
    /// chapter one. Nothing else jumps the queue - a chapter's translation is
    /// looked at rather than waited on, and every other job is worked in the
    /// order the reader put it in, whichever kind it is. Either takes over at
    /// a batch boundary, which is where this is asked.
    #[must_use]
    pub fn next_batch(
        &self,
        kept: &Kept<'_>,
        lead: Option<Lead>,
        width: usize,
    ) -> Option<(JobId, Batch)> {
        let reading = lead.filter(|lead| lead.is_reading).map(|lead| lead.open);
        let leading = reading.and_then(|chapter| self.for_chapter(chapter, JobKind::Speak));
        // A job the cache already answers for has nothing to ask, and must
        // not stand in front of one that does.
        let again = self.queue.iter().filter(|job| job.is_again());
        again
            .chain(leading)
            .chain(&self.queue)
            .filter(|job| job.status.is_runnable())
            .map(|job| {
                let from = lead
                    .filter(|lead| job.chapter() == Some(lead.open))
                    .map_or(0, |lead| lead.in_hand);
                (job.id, job.batch(kept, from, width))
            })
            .find(|(_, batch)| !batch.is_empty())
    }

    /// Which job owns the pass in flight.
    #[must_use]
    pub fn running(&self) -> Option<JobId> {
        self.running.as_ref().map(|(id, _)| *id)
    }

    /// Puts finished jobs of `kind` back to work, those of the open book's
    /// `chapter` or all of them.
    ///
    /// Throwing an answer away leaves its chapter short of a sentence
    /// again, and a job that stopped because there was nothing left to do
    /// is exactly the job that now has something - the one of the kind
    /// that was thrown away, since the other still has all of its own. A saved
    /// article's is left to whoever keeps the list of them, which says how many
    /// are worked at once.
    pub fn revive_finished(&mut self, chapter: Option<usize>, kind: JobKind) {
        for job in &mut self.queue {
            let touched =
                (job.chapter()).is_some_and(|at| chapter.is_none_or(|chapter| chapter == at));
            if touched && job.kind == kind && job.status == JobStatus::Done {
                job.revive();
            }
        }
    }

    /// Puts a job back to work, keeping what it gave up on.
    pub fn revive(&mut self, id: JobId) {
        if let Some(job) = self.job_mut(id) {
            job.revive();
        }
    }

    /// Puts a job back to work and asks again for what it gave up on.
    pub fn retry(&mut self, id: JobId) {
        if let Some(job) = self.job_mut(id) {
            job.retry();
        }
    }

    /// Holds a job where it stands. The queue passes over it until it is
    /// started again.
    pub fn pause(&mut self, id: JobId) {
        if let Some(job) = self.job_mut(id) {
            job.status = JobStatus::Paused;
        }
    }

    /// Takes a job out of the queue for good.
    pub fn cancel(&mut self, id: JobId) {
        self.keep_only(|job| job.id != id);
    }

    /// Drops every job but those `is_kept`, and the pass in flight with its
    /// job.
    fn keep_only(&mut self, is_kept: impl FnMut(&Job) -> bool) {
        self.queue.retain(is_kept);
        if self.running().is_some_and(|id| self.job(id).is_none()) {
            self.running = None;
        }
    }

    /// Moves each of `picked` one place through the queue.
    ///
    /// Walked from the end the jobs are moving towards, so that a run of
    /// them keeps its order rather than piling onto one place.
    pub fn shift(&mut self, picked: &[JobId], up: bool) {
        let mut places: Vec<usize> = picked
            .iter()
            .filter_map(|id| self.queue.iter().position(|job| job.id == *id))
            .collect();
        places.sort_unstable();
        if !up {
            places.reverse();
        }
        for at in places {
            let to = if up {
                at.checked_sub(1)
            } else {
                (at + 1 < self.queue.len()).then(|| at + 1)
            };
            if let Some(to) = to {
                self.queue.swap(at, to);
            }
        }
    }

    /// Drops the open book's jobs, which opening another book does: their
    /// sentences belong to chapters nobody holds any more. A saved
    /// article's are kept, and so is its pass in flight, which the next
    /// settle still has to hear from.
    pub fn forget_open(&mut self) {
        self.keep_only(|job| job.saved_from().is_some());
    }
}

//! One job: a chapter's sentences, the kind of answer wanted for them, and
//! how far it has got.

use std::borrow::Cow;
use std::collections::HashSet;

use crate::common::batch::Batch;
use crate::reader::{Chapter, split_sentences};
use rust_i18n::t;

use crate::client::queue::kept::Kept;
use crate::client::voice::{TranslatorState, VoiceState};

/// What a job asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobKind {
    /// Reading the chapter aloud.
    Speak,
    /// Translating it into English.
    Translate,
}

impl JobKind {
    /// Both, the voice first.
    pub const ALL: [Self; 2] = [Self::Speak, Self::Translate];

    /// How the jobs board writes it.
    #[must_use]
    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::Speak => t!("jobs.kind.speak"),
            Self::Translate => t!("jobs.kind.translate"),
        }
    }
}

/// What a job's sentences are of: a chapter of the open book, one sentence
/// of it, or an article saved to read later, by its page's address,
/// whichever book is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Belongs {
    /// The chapter at this index of the open book.
    Chapter(usize),
    /// One sentence of the open book, whose English is asked for again.
    Sentence,
    /// The article saved from this address.
    Saved(String),
}

/// Names one job for as long as the session holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId(pub(super) u64);

/// Where a job stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStatus {
    /// Queued, and will run when the voice reaches it.
    Waiting,
    /// The pass in flight is this job's.
    Running,
    /// Held by the reader; the queue passes over it.
    Paused,
    /// Every sentence is spoken for, but for those given up on.
    Done,
    /// The voice was lost under it.
    Failed,
}

impl JobStatus {
    /// Whether the queue would run this job if it reached it.
    pub(super) const fn is_runnable(self) -> bool {
        matches!(self, Self::Waiting | Self::Running)
    }

    /// How the jobs board writes it.
    #[must_use]
    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::Waiting => t!("jobs.status.waiting"),
            Self::Running => t!("jobs.status.running"),
            Self::Paused => t!("jobs.status.paused"),
            Self::Done => t!("jobs.status.done"),
            Self::Failed => t!("jobs.status.failed"),
        }
    }
}

/// The sentences a job cuts `text` into, which are the cache's keys: what
/// counting how much of a text is spoken has to count over.
#[must_use]
pub fn sentences_of(text: &str) -> Vec<String> {
    split_sentences(text)
        .into_iter()
        .map(|span| text[span].to_owned())
        .collect()
}

/// What the chapter `at` this place in its book is called: its own title,
/// else its number, so that two without one are told apart.
#[must_use]
pub fn title_of(chapter: &Chapter, at: usize) -> Cow<'_, str> {
    chapter
        .title
        .as_deref()
        .map_or_else(|| t!("chapter.untitled", number = at + 1), Cow::Borrowed)
}

/// One chapter's worth of one kind of work.
#[derive(Debug)]
pub struct Job {
    pub(super) id: JobId,
    pub(super) belongs: Belongs,
    pub(super) kind: JobKind,
    pub(super) title: String,
    sentences: Vec<String>,
    /// Sentences that have failed once. A second failure gives up on them:
    /// the device fails a pass for reasons the next pass does not have, so
    /// one is not proof of anything about the sentence.
    stumbled: HashSet<String>,
    /// Sentences given up on, which no longer stand between this job and
    /// being done.
    unmet: HashSet<String>,
    pub(super) status: JobStatus,
}

impl Job {
    /// A job of `kind` for what it `belongs` to, of `sentences`
    /// as [`sentences_of`] cuts them.
    pub(super) fn new(
        id: JobId,
        belongs: Belongs,
        kind: JobKind,
        title: &str,
        sentences: Vec<String>,
    ) -> Self {
        Self {
            id,
            belongs,
            kind,
            title: title.to_owned(),
            sentences,
            stumbled: HashSet::new(),
            unmet: HashSet::new(),
            status: JobStatus::Waiting,
        }
    }

    /// Names it.
    #[must_use]
    pub const fn id(&self) -> JobId {
        self.id
    }

    /// Which chapter of the open book it works, unless it is one sentence's
    /// or a saved article's.
    #[must_use]
    pub const fn chapter(&self) -> Option<usize> {
        match self.belongs {
            Belongs::Chapter(chapter) => Some(chapter),
            Belongs::Sentence | Belongs::Saved(_) => None,
        }
    }

    /// What its sentences are of.
    #[must_use]
    #[cfg(test)]
    pub const fn belongs(&self) -> &Belongs {
        &self.belongs
    }

    /// What it asks for.
    #[must_use]
    pub const fn kind(&self) -> JobKind {
        self.kind
    }

    /// What that chapter is called.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Where it stands.
    #[must_use]
    pub const fn status(&self) -> JobStatus {
        self.status
    }

    /// How many sentences it has given up on.
    #[must_use]
    pub fn unmet(&self) -> usize {
        self.unmet.len()
    }

    /// Whether it gave up on `sentence`.
    #[must_use]
    pub fn gave_up_on(&self, sentence: &str) -> bool {
        self.unmet.contains(sentence)
    }

    /// The address of the saved article it works, if it works one.
    pub(super) fn saved_from(&self) -> Option<&str> {
        match &self.belongs {
            Belongs::Saved(url) => Some(url),
            Belongs::Chapter(_) | Belongs::Sentence => None,
        }
    }

    /// Whether it asks again for the English of a sentence that has some.
    pub(super) fn is_again(&self) -> bool {
        self.belongs == Belongs::Sentence
    }

    /// Whether it asks again for the English of `sentence`.
    pub(super) fn is_again_of(&self, sentence: &str) -> bool {
        self.is_again() && self.sentences.iter().any(|held| held == sentence)
    }

    /// Whether nothing more is to be asked of `sentence`: it is given up on,
    /// or answered. One asked for again is not answered yet: the English
    /// `kept` holds is the one to be replaced.
    fn is_settled(&self, kept: &Kept<'_>, sentence: &str) -> bool {
        self.unmet.contains(sentence) || (!self.is_again() && kept.holds(self.kind, sentence))
    }

    /// The sentences still to answer for, in reading order.
    pub fn unanswered<'a>(&'a self, kept: &'a Kept<'_>) -> impl Iterator<Item = &'a str> {
        self.sentences
            .iter()
            .map(String::as_str)
            .filter(|sentence| !self.is_settled(kept, sentence))
    }

    /// How many of how many are spoken for, which is what a row counts.
    ///
    /// A job that has stopped is answered for without the walk: it stopped
    /// because everything but what it gave up on was spoken, and a queued
    /// book is mostly rows in that state.
    #[must_use]
    pub fn progress(&self, kept: &Kept<'_>) -> (usize, usize) {
        let total = self.sentences.len();
        if !self.status.is_runnable() {
            return (total.saturating_sub(self.unmet.len()), total);
        }
        (total - self.unanswered_count(kept), total)
    }

    /// Whether nothing is left to answer for.
    pub(super) fn is_answered(&self, kept: &Kept<'_>) -> bool {
        self.unanswered(kept).next().is_none()
    }

    /// How many are still to answer for.
    pub(super) fn unanswered_count(&self, kept: &Kept<'_>) -> usize {
        self.unanswered(kept).count()
    }

    /// Whether it was done, and has something to answer for again: an answer
    /// it finished on is gone.
    #[must_use]
    pub fn has_lapsed(&self, kept: &Kept<'_>) -> bool {
        self.status == JobStatus::Done && !self.is_answered(kept)
    }

    /// What to ask for next, walking from `from` and picking up what was
    /// left behind it.
    ///
    /// A sentence already picked is skipped rather than asked for twice:
    /// a cache is keyed by the words, so a chapter that says the same
    /// thing twice would otherwise spend two rows on one answer. What one
    /// pass may cost is the thread's to cut, since it is the same rule
    /// wherever a batch was composed.
    #[must_use]
    pub fn batch(&self, kept: &Kept<'_>, from: usize, width: usize) -> Batch {
        let picked = self.picked(kept, from, width);
        match self.kind {
            JobKind::Speak => Batch::Speak(picked),
            JobKind::Translate if self.is_again() => Batch::Retranslate(picked),
            JobKind::Translate => Batch::Translate(picked),
        }
    }

    /// Which sentences the next pass is composed of.
    fn picked(&self, kept: &Kept<'_>, from: usize, width: usize) -> Vec<String> {
        let total = self.sentences.len();
        let from = from.min(total);
        let mut picked: Vec<String> = Vec::with_capacity(width);
        for index in (from..total).chain(0..from) {
            let sentence = self.sentences[index].as_str();
            if self.is_settled(kept, sentence) {
                continue;
            }
            if picked.iter().any(|already| already == sentence) {
                continue;
            }
            picked.push(sentence.to_owned());
            if picked.len() == width {
                break;
            }
        }
        picked
    }

    /// Whether it would run, but has something left to ask of a model that
    /// will never answer it: a saved book brings its own audio, and needs none.
    pub(super) fn is_unanswerable(
        &self,
        voice: &VoiceState,
        translator: &TranslatorState,
        kept: &Kept<'_>,
    ) -> bool {
        let is_gone = match self.kind {
            JobKind::Speak => matches!(voice, VoiceState::Failed(_)),
            JobKind::Translate => !translator.is_usable(),
        };
        self.status.is_runnable() && is_gone && !self.is_answered(kept)
    }

    /// Records that `sentence` did not come back, giving up on it if this
    /// is the second time.
    pub(super) fn missed(&mut self, sentence: &str) {
        if !self.stumbled.insert(sentence.to_owned()) {
            self.unmet.insert(sentence.to_owned());
        }
    }

    /// Whether waking it would put it back to work: a job that is held or
    /// failed, or one that finished with sentences it gave up on once. A
    /// job finished whole has nothing to ask, and waking it would only
    /// finish it again; one with an answer thrown away is revived where the
    /// answer is, or where [`Job::has_lapsed`] is asked.
    pub(super) fn is_worth_waking(&self) -> bool {
        match self.status {
            JobStatus::Done => !self.stumbled.is_empty(),
            status => !status.is_runnable(),
        }
    }

    /// Puts it back among the waiting, keeping what it gave up on: a job
    /// woken because one clip was thrown away has not been asked to try
    /// every sentence its chapter could not speak.
    pub(super) fn revive(&mut self) {
        self.status = JobStatus::Waiting;
        self.stumbled.clear();
    }

    /// Puts it back among the waiting and asks again for what it gave up
    /// on, which is what starting a job by hand means: the reader has
    /// looked at the `未成` count and asked for those sentences too.
    pub(super) fn retry(&mut self) {
        self.revive();
        self.unmet.clear();
    }
}

//! Standing in for the thread that owns the models.
//!
//! It holds the ends of the channels that thread would have owned, so a
//! test answers the way the thread answers and what it drives is the path
//! the thread drives rather than the fields behind it.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender};

use crate::client::fixtures::SAMPLE_RATE;
use crate::client::voice::{Reply, Request};
use crate::common::batch::Batch;
use crate::common::clip::Spoken;

/// The far ends of a [`Speech`](crate::client::voice::Speech)'s channels.
pub struct SpeechDouble {
    /// What the voice asked the thread for.
    pub requests: Mutex<Receiver<Request>>,
    /// Where the thread would have answered.
    pub replies: Sender<Reply>,
}

impl SpeechDouble {
    /// Answers as a thread that has read the checkpoints.
    pub fn loaded(&self, rate: u32) {
        let _ = self.replies.send(Reply::Loaded(Ok(rate)));
    }

    /// Answers as a thread that could not.
    pub fn failed(&self, why: &str) {
        let _ = self.replies.send(Reply::Loaded(Err(why.to_owned())));
    }

    /// The batch it was asked for, if it was asked for one.
    pub fn asked(&self) -> Option<Batch> {
        self.request().map(|request| request.batch)
    }

    /// The whole request, for a test that cares who it was asked of.
    pub fn request(&self) -> Option<Request> {
        self.requests.lock().ok()?.try_recv().ok()
    }

    /// The sentences of that batch, for a test that cares which rather
    /// than which kind.
    pub fn asked_for(&self) -> Option<Vec<String>> {
        self.asked().map(|batch| batch.sentences().to_vec())
    }

    /// Answers as a thread whose batch could not be met at all.
    pub fn abandoned(&self, why: &str) {
        let _ = self.replies.send(Reply::Abandoned(why.to_owned()));
    }

    /// Answers for one sentence that could not be spoken.
    pub fn spoke_badly(&self, sentence: &str, why: &str) {
        let _ = self
            .replies
            .send(Reply::Spoke(sentence.to_owned(), Err(why.to_owned())));
    }

    /// Answers as a thread whose pass the app gave up on.
    pub fn cancelled(&self) {
        let _ = self.replies.send(Reply::Cancelled);
    }

    /// Answers as a thread whose device failed under it.
    pub fn lost(&self, why: &str) {
        let _ = self.replies.send(Reply::Lost(why.to_owned()));
    }

    /// Answers as a thread moved off a barred chip, asking `rows` a request.
    pub fn on_cpu(&self, rows: usize) {
        let _ = self.replies.send(Reply::OnCpu(rows));
    }

    /// Answers for one sentence that was translated.
    pub fn translated(&self, sentence: &str, english: &str) {
        let _ = self.replies.send(Reply::Translated(
            sentence.to_owned(),
            Ok(english.to_owned()),
        ));
    }

    /// Answers as a thread whose translator would not read.
    pub fn translator_lost(&self, why: &str) {
        let _ = self.replies.send(Reply::TranslatorLost(why.to_owned()));
    }

    /// Answers for one sentence with `seconds` of audible samples,
    /// encoded the way the thread itself would encode them.
    ///
    /// # Panics
    ///
    /// The codec refuses a tone, which it never does.
    pub fn spoke(&self, sentence: &str, seconds: f32) {
        let samples = vec![0.5; (seconds * SAMPLE_RATE as f32) as usize];
        let spoken = Spoken::of(&samples, SAMPLE_RATE).expect("the codec takes what a voice makes");
        let _ = self
            .replies
            .send(Reply::Spoke(sentence.to_owned(), Ok(spoken)));
    }
}

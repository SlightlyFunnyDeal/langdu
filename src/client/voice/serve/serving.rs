//! What the voice thread answers with, for as long as it runs.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use crate::client::voice::{Checkpoints, Reply, Request, Signals};
use crate::client::wake::Waking;
use crate::common::voice::LANGUAGE;
use crate::tts::SpeechOptions;

/// What the thread answers with, for as long as it runs: where its models
/// are, how the voice is asked to read, its ends of both channels, and the
/// signals the app reaches it through.
pub struct Serving<'a> {
    pub(super) checkpoints: &'a Checkpoints,
    pub(super) options: SpeechOptions,
    pub(super) inbox: &'a Receiver<Request>,
    pub(super) outbox: &'a Waking<Reply>,
    pub(super) signals: &'a Arc<Signals>,
}

impl<'a> Serving<'a> {
    /// Serving `checkpoints`, asked through `inbox` and answering on
    /// `outbox`.
    pub fn new(
        checkpoints: &'a Checkpoints,
        inbox: &'a Receiver<Request>,
        outbox: &'a Waking<Reply>,
        signals: &'a Arc<Signals>,
    ) -> Self {
        Self {
            checkpoints,
            options: SpeechOptions {
                language: Some(LANGUAGE.to_owned()),
                ..SpeechOptions::default()
            },
            inbox,
            outbox,
            signals,
        }
    }
}

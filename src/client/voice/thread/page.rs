//! What stands for the synthesis thread in a page of a browser.

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

use crate::client::voice::{Checkpoints, Reply, Request, Signals};
use crate::client::wake::Waking;
use crate::reader::Reader;

/// What it is handed: what it reads, and its ends of the channels.
pub(super) struct Taken {
    pub(super) checkpoints: Checkpoints,
    pub(super) inbox: Receiver<Request>,
    pub(super) outbox: Waking<Reply>,
    pub(super) signals: Arc<Signals>,
}

/// Lets go of `taken`, so the voice is said to be gone.
pub(super) fn start(
    taken: Taken,
    reader: Arc<Reader>,
    on_cpu: bool,
    moved_batch: usize,
) -> Option<JoinHandle<()>> {
    let _ = (taken, reader, on_cpu, moved_batch);
    None
}

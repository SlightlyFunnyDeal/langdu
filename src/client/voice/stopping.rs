//! The synthesis thread's own lifecycle: what reaches a pass in flight,
//! and how the process puts the device down before it exits.
//!
//! Nothing in the app speaks through this. Sentences go to the voice over
//! [`Speech`](super::Speech)'s channels; this is what a request in flight
//! and a quitting process reach instead.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

/// What reaches a pass already in flight.
///
/// Apart from the channels because a request in flight is exactly what
/// they are about: a pass runs for tens of seconds, and neither quitting
/// nor cancelling can wait behind the batch it is asking to stop.
#[derive(Debug, Default)]
pub struct Signals {
    /// The process is going; the thread returns wherever it stands.
    hang_up: AtomicBool,
    /// This pass is no longer wanted, but the voice still is.
    abandon: AtomicBool,
}

impl Signals {
    /// Whether the pass in flight should carry on.
    pub fn should_carry_on(&self) -> bool {
        !self.is_hanging_up() && !self.is_abandoned()
    }

    /// Whether the thread should stop altogether.
    pub fn is_hanging_up(&self) -> bool {
        self.hang_up.load(Ordering::Relaxed)
    }

    /// Whether the pass in flight was given up on by the app.
    pub fn is_abandoned(&self) -> bool {
        self.abandon.load(Ordering::Relaxed)
    }

    /// Gives up on the pass in flight, keeping the voice.
    pub fn abandon(&self) {
        self.abandon.store(true, Ordering::Relaxed);
    }

    /// Forgets a cancellation, which the thread does as a pass begins: the
    /// flag is about the pass that was in flight when it was raised.
    pub fn take_abandonment(&self) {
        self.abandon.store(false, Ordering::Relaxed);
    }
}

/// The synthesis thread, held so that the process can outlive it.
///
/// Nothing in the app reaches the voice through this — that is
/// [`Speech`](super::Speech)
/// and its channels. This is only what a caller needs to put the device
/// down before the process exits.
#[derive(Debug)]
pub struct SynthesisThread {
    signals: Arc<Signals>,
    /// None in a page, which has a worker for the thread.
    handle: Option<JoinHandle<()>>,
}

impl SynthesisThread {
    pub(super) const fn new(signals: Arc<Signals>, handle: Option<JoinHandle<()>>) -> Self {
        Self { signals, handle }
    }

    /// Asks the thread to stop and waits for it to.
    ///
    /// Waiting is the point. The graphics driver installs process exit
    /// handlers that tear its own state down, and a thread still computing
    /// through that state as they run is a segmentation fault — which is
    /// what quitting mid-batch used to be. The driver's own threads are not
    /// waited for here: on Unix the `langdu` command skips the handlers.
    pub fn stop(self) {
        self.signals.hang_up.store(true, Ordering::Relaxed);
        drop(self.handle.map(JoinHandle::join));
    }
}

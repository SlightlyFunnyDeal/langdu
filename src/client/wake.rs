//! How a thread wakes a frontend that sleeps between frames: the channels
//! its threads answer on wake it at each send, and when a thread ends.
//!
//! The one waker is the process's, which has one event loop. A frontend
//! that draws by the clock sets none, and a wake then does nothing.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SendError, Sender};

static WAKER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

static STATE: AtomicU8 = AtomicU8::new(ASLEEP);

/// The frontend waits, and the next send wakes it.
const ASLEEP: u8 = 0;
/// It is coming back by itself, so no send need wake it: a thread sending
/// faster than frames are drawn does not start each of them.
const AWAKE: u8 = 1;
/// Something was sent since it last looked.
const SENT: u8 = 2;

/// Wakes the frontend by `waker` from now on. Only the first is kept.
pub fn wake_with(waker: impl Fn() + Send + Sync + 'static) {
    let _ = WAKER.set(Box::new(waker));
}

/// Wakes the frontend, unless it is awake.
fn wake() {
    let Some(waker) = WAKER.get() else {
        return;
    };
    if STATE.swap(SENT, Ordering::SeqCst) == ASLEEP {
        waker();
    }
}

/// Whether anything was sent since the last look. The frontend asks once a
/// frame, at its end, and comes back soon where it was; where it was not,
/// the next send wakes it.
pub fn was_sent() -> bool {
    let looked = |state| if state == SENT { AWAKE } else { ASLEEP };
    STATE.update(Ordering::SeqCst, Ordering::SeqCst, looked) == SENT
}

/// A channel whose sending half wakes the frontend.
pub fn channel<T>() -> (Waking<T>, Receiver<T>) {
    let (sender, receiver) = mpsc::channel();
    let waking = Waking {
        sender,
        _bell: Bell,
    };
    (waking, receiver)
}

/// A sender that wakes the frontend at each send, and when it is dropped.
#[derive(Debug)]
pub struct Waking<T> {
    // Before the bell, as fields drop in order: the frame a dropped sender
    // wakes finds its channel hung up.
    sender: Sender<T>,
    _bell: Bell,
}

impl<T> Waking<T> {
    /// Sends `value` and wakes the frontend.
    ///
    /// # Errors
    ///
    /// The receiver is gone.
    pub fn send(&self, value: T) -> Result<(), SendError<T>> {
        self.sender.send(value)?;
        wake();
        Ok(())
    }
}

// Written out, since a derive would ask for a `T` that is `Clone`.
impl<T> Clone for Waking<T> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            _bell: Bell,
        }
    }
}

/// Wakes the frontend when dropped.
#[derive(Debug)]
struct Bell;

impl Drop for Bell {
    fn drop(&mut self) {
        wake();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::TryRecvError;
    use std::sync::{Arc, Mutex};

    use super::{channel, wake_with, was_sent};
    use crate::test_process::in_own_process;

    /// A frontend asleep is woken by the first send alone; awake, it is
    /// told of a send by its own look, and sleeps after a look with none.
    #[test]
    fn a_send_wakes_only_a_sleeping_frontend() {
        in_own_process(
            "client::wake::tests::a_send_wakes_only_a_sleeping_frontend",
            || {
                let woken = Arc::new(AtomicUsize::new(0));
                let counted = Arc::clone(&woken);
                wake_with(move || {
                    counted.fetch_add(1, Ordering::SeqCst);
                });
                let woken = || woken.load(Ordering::SeqCst);
                let (says, _heard) = channel();

                says.send(1).expect("heard");
                says.send(2).expect("heard");
                assert_eq!(woken(), 1, "each of a burst woke it");

                assert!(was_sent());
                says.send(3).expect("heard");
                assert_eq!(woken(), 1, "a send woke it awake");
                assert!(was_sent(), "a send while it was awake was missed");

                assert!(!was_sent());
                says.send(4).expect("heard");
                assert_eq!(woken(), 2, "it slept through a send");
            },
        );
    }

    /// The frame a thread's end wakes finds the channel hung up, not empty.
    #[test]
    fn a_sender_dropped_wakes_once_its_channel_is_hung_up() {
        in_own_process(
            "client::wake::tests::a_sender_dropped_wakes_once_its_channel_is_hung_up",
            || {
                let (says, heard) = channel::<()>();
                let (heard, found) = (Mutex::new(heard), Arc::new(Mutex::new(None)));
                let finding = Arc::clone(&found);
                wake_with(move || {
                    let heard = heard.lock().expect("the receiver").try_recv();
                    *finding.lock().expect("what was found") = Some(heard);
                });

                drop(says);

                let found = *found.lock().expect("what was found");
                assert_eq!(found, Some(Err(TryRecvError::Disconnected)));
            },
        );
    }
}

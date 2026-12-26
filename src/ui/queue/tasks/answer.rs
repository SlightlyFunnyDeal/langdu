//! One answer a thread owes: work started on a thread of its own, sending
//! what it came to once, and waited on a frame at a time until it lands,
//! its task is cancelled, or the thread dies without a word. One too short
//! to list is owed under no task.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::Duration;

use super::{TaskId, Tasks};
use crate::client::background;
use crate::client::wake;
use crate::common::command::IN_A_PAGE;

/// What a thread has come to.
pub enum Heard<T> {
    /// Nothing yet.
    Waiting,
    /// Its task was cancelled, which lets the thread go.
    Cancelled,
    /// What it sent.
    Answered(T),
    /// Nothing, and nothing ever will be: only a panic hangs the thread up
    /// without a word.
    Lost,
}

/// The answer a thread owes, listed under no task.
pub struct Owed<T> {
    // Behind a lock because a receiver is not `Sync`, and a resource is.
    done: Mutex<Receiver<T>>,
}

impl<T: Send + 'static> Owed<T> {
    /// Starts a thread called `name` doing `work`.
    ///
    /// # Errors
    ///
    /// No thread could be started.
    pub fn spawn(name: &str, work: impl FnOnce() -> T + Send + 'static) -> std::io::Result<Self> {
        let (says, done) = wake::channel();
        background::start(name, move || {
            let _ = says.send(work());
        })?;
        Ok(Self {
            done: Mutex::new(done),
        })
    }

    /// The same, of `work` that waits on the network, which in a page of a
    /// browser is only ever asked after.
    ///
    /// # Errors
    ///
    /// No thread could be started.
    pub fn spawn_async(
        name: &str,
        work: impl Future<Output = T> + Send + 'static,
    ) -> std::io::Result<Self> {
        let (says, done) = wake::channel();
        background::start_async(name, async move {
            let _ = says.send(work.await);
        })?;
        Ok(Self {
            done: Mutex::new(done),
        })
    }
}

impl<T> Owed<T> {
    /// What its thread sent.
    ///
    /// # Errors
    ///
    /// Nothing yet, or nothing ever, the thread having panicked.
    pub fn heard(&self) -> Result<T, TryRecvError> {
        (self.done.lock()).map_or(Err(TryRecvError::Disconnected), |done| done.try_recv())
    }

    /// The same, waiting up to `patience` for it: the frame stands still
    /// meanwhile, so for work that is nearly always done at once.
    ///
    /// # Errors
    ///
    /// Nothing by then, or nothing ever, the thread having panicked.
    pub fn heard_within(&self, patience: Duration) -> Result<T, TryRecvError> {
        if IN_A_PAGE {
            // The work was done as it was asked for, and nothing may wait.
            return self.heard();
        }
        let done = self.done.lock().map_err(|_| TryRecvError::Disconnected)?;
        done.recv_timeout(patience).map_err(|error| match error {
            RecvTimeoutError::Timeout => TryRecvError::Empty,
            RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
        })
    }
}

/// The answer a thread owes, and the task it is listed under.
pub struct Answer<T> {
    owed: Owed<T>,
    task: TaskId,
}

impl<T: Send + 'static> Answer<T> {
    /// Starts a thread called `name` doing `work`, listed under `task`.
    ///
    /// # Errors
    ///
    /// No thread could be started.
    pub fn spawn(
        name: &str,
        task: TaskId,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> std::io::Result<Self> {
        let owed = Owed::spawn(name, work)?;
        Ok(Self { owed, task })
    }

    /// The same, of `work` that waits on the network.
    ///
    /// # Errors
    ///
    /// No thread could be started.
    pub fn spawn_async(
        name: &str,
        task: TaskId,
        work: impl Future<Output = T> + Send + 'static,
    ) -> std::io::Result<Self> {
        let owed = Owed::spawn_async(name, work)?;
        Ok(Self { owed, task })
    }

    /// An answer standing in flight under `task`, answered by whatever the
    /// returned end sends, which is what the thread would have done.
    #[cfg(test)]
    pub fn standing(task: TaskId) -> (Self, std::sync::mpsc::Sender<T>) {
        let (says, done) = std::sync::mpsc::channel();
        let owed = Owed {
            done: Mutex::new(done),
        };
        (Self { owed, task }, says)
    }
}

impl<T> Answer<T> {
    /// The task it is listed under.
    #[must_use]
    pub const fn task(&self) -> TaskId {
        self.task
    }

    /// What its thread has come to, its task's state read in `tasks`.
    pub fn heard(&self, tasks: &Tasks) -> Heard<T> {
        if !tasks.is_running(self.task) {
            return Heard::Cancelled;
        }
        match self.owed.heard() {
            Ok(answered) => Heard::Answered(answered),
            Err(TryRecvError::Empty) => Heard::Waiting,
            Err(TryRecvError::Disconnected) => Heard::Lost,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    /// A wait takes the answer that comes within it, and no longer than
    /// it was given over one that does not.
    #[test]
    fn a_wait_ends_at_the_answer_or_at_its_patience() {
        let soon = Owed::spawn("soon", || thread::sleep(Duration::from_millis(20)));
        let never: std::io::Result<Owed<()>> = Owed::spawn("never", || {
            loop {
                thread::park();
            }
        });

        let soon = soon.expect("a thread");
        assert_eq!(soon.heard_within(Duration::from_secs(60)), Ok(()));
        let never = never.expect("a thread");
        let heard = never.heard_within(Duration::from_millis(1));
        assert_eq!(heard, Err(TryRecvError::Empty));
    }
}

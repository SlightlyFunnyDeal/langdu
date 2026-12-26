//! What a piece is fetched by: a thread that downloads it, and compiles one
//! that is a dictionary, saying how far it has got as it goes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;

use crate::client::fetch::{Fetchable, Said, begin};
use crate::client::paths::data_dir;
use crate::client::wake;

/// What fetches a piece.
#[derive(Debug)]
enum Doing {
    /// A thread of its own, over the network.
    Thread,
    /// Nothing: each fetch started is held for the test to answer.
    #[cfg(test)]
    Doubled(Arc<std::sync::Mutex<Vec<PieceDouble>>>),
}

/// Where pieces are fetched to, and what fetches them.
#[derive(Debug)]
pub struct PieceReach {
    doing: Doing,
    /// The directory every fetch lands under.
    pub root: PathBuf,
}

impl PieceReach {
    /// Into the data directory, over the network.
    #[must_use]
    pub fn online() -> Self {
        Self {
            doing: Doing::Thread,
            root: data_dir(),
        }
    }

    /// Starts fetching `what` until `stop` is set, a dictionary compiled
    /// into `dir`, and answers with what is heard of it.
    ///
    /// # Errors
    ///
    /// No thread could be started.
    pub fn start(
        &self,
        what: Fetchable,
        stop: Arc<AtomicBool>,
        dir: &Path,
    ) -> std::io::Result<Receiver<Said>> {
        let (says, heard) = wake::channel();
        match &self.doing {
            Doing::Thread => {
                let (root, dir) = (self.root.clone(), dir.to_owned());
                begin(what, root, dir, stop, says)?;
            }
            #[cfg(test)]
            Doing::Doubled(started) => started
                .lock()
                .expect("the fetches started")
                .push(PieceDouble { what, stop, says }),
        }
        Ok(heard)
    }
}

/// A fetch started under test, answered by whatever its `says` is sent.
#[cfg(test)]
#[derive(Debug)]
pub struct PieceDouble {
    /// What is fetched.
    pub what: Fetchable,
    /// The stop its thread would look at.
    pub stop: Arc<AtomicBool>,
    /// What its thread would say.
    pub says: wake::Waking<Said>,
}

#[cfg(test)]
impl PieceReach {
    /// Fetching nothing, into a directory with nothing in it.
    pub fn doubled() -> Self {
        Self {
            doing: Doing::Doubled(Arc::default()),
            root: data_dir(),
        }
    }

    /// The oldest fetch started and not yet taken.
    pub fn taken(&self) -> Option<PieceDouble> {
        let Doing::Doubled(started) = &self.doing else {
            return None;
        };
        let mut started = started.lock().expect("the fetches started");
        (!started.is_empty()).then(|| started.remove(0))
    }
}

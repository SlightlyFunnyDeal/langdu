//! What a piece is fetched by: a thread that downloads it, and compiles one
//! that is a dictionary, saying how far it has got as it goes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;

#[cfg(not(target_arch = "wasm32"))]
use crate::client::background;
use crate::client::fetch::Fetchable;
#[cfg(target_arch = "wasm32")]
use crate::client::fetch::page::{self, Heard};
#[cfg(not(target_arch = "wasm32"))]
use crate::client::fetch::{Fetched, fetch};
use crate::client::paths::data_dir;
use crate::client::shelf::Staged;
use crate::client::wake::{self, Waking};

/// What the thread says as it goes.
#[derive(Debug)]
pub enum Said {
    /// This much of it is there, as a whole percent.
    Arriving(u8),
    /// The fetch is over and nothing more is written: what it staged, for a
    /// dictionary, or why it failed.
    Ended(Result<Option<Staged>, String>),
}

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

#[cfg(not(target_arch = "wasm32"))]
/// Fetches on a thread of its own, as [`fetch_saying`] does.
fn begin(
    what: Fetchable,
    root: PathBuf,
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    says: Waking<Said>,
) -> std::io::Result<()> {
    background::start("langdu-fetch", move || {
        fetch_saying(what, &root, &dir, &stop, &says);
    })
}

/// Has the page's script fetch its voice, the only piece a page has.
#[cfg(target_arch = "wasm32")]
fn begin(
    _: Fetchable,
    _: PathBuf,
    _: PathBuf,
    stop: Arc<AtomicBool>,
    says: Waking<Said>,
) -> std::io::Result<()> {
    page::begin(stop, move |heard| {
        let _ = says.send(match heard {
            Heard::Arriving(percent) => Said::Arriving(percent),
            Heard::Ended(how) => Said::Ended(how.map(|()| None)),
        });
    });
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
/// Fetches `what` under `root` until `stop` is set, staging a dictionary in
/// `dir`, and tells `says` how far it has got and how it ended.
fn fetch_saying(what: Fetchable, root: &Path, dir: &Path, stop: &AtomicBool, says: &Waking<Said>) {
    let mut say = |did| {
        if let Fetched::Arriving(percent) = did {
            let _ = says.send(Said::Arriving(percent));
        }
    };
    let ended = fetch(what, root, stop, &mut say).and_then(|()| what.staged_from(root, dir));
    let _ = says.send(Said::Ended(ended));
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
    pub says: Waking<Said>,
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

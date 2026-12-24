//! The one-off work a reader starts - a page fetched, a book exported, a
//! book's own audio read in, a dictionary imported, a voice downloaded -
//! listed in the jobs above the queue.
//!
//! Each runs at once on a thread of its own rather than waiting its turn,
//! but for downloads, which go one at a time, and none is kept between
//! sessions. A finished one stays listed until a
//! book is opened, so a reader who looks away still sees how it ended.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy_ecs::prelude::Resource;
use rust_i18n::t;

use crate::client::fetch::Fetchable;
use crate::ui::book::pieces::called;
use crate::ui::queue::jobs::JobStatus;

mod answer;

pub use self::answer::{Answer, Heard, Owed};

/// Which task a row stands for, unique for the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TaskId(u64);

/// What a task does, and to what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskKind {
    /// A web page fetched to be read.
    Fetch {
        /// The page's address.
        url: String,
    },
    /// The open book written out as an audio EPUB.
    Export {
        /// Where the archive goes.
        to: PathBuf,
    },
    /// What an EPUB carries of its own read into the caches.
    Import {
        /// The book read.
        from: PathBuf,
    },
    /// A dictionary compiled from its files and put on the list.
    Dictionary {
        /// The file it was picked by.
        from: PathBuf,
    },
    /// The feed an address names found and followed.
    Follow {
        /// The address typed.
        url: String,
    },
    /// A voice, the translator, the recordings or a dictionary downloaded.
    Piece {
        /// Which.
        what: Fetchable,
    },
    /// Every feed followed fetched again.
    Refresh {
        /// How many feeds were asked.
        feeds: usize,
    },
}

/// Where a task stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    /// Its thread is still working.
    Running,
    /// It finished.
    Done,
    /// It ended without doing what it was for.
    Failed,
    /// The reader stopped it.
    Cancelled,
}

impl TaskStatus {
    /// What the status column calls it.
    fn label(self) -> String {
        match self {
            Self::Running => JobStatus::Running.label(),
            Self::Done => JobStatus::Done.label(),
            Self::Failed => JobStatus::Failed.label(),
            Self::Cancelled => t!("jobs.status.cancelled"),
        }
        .into_owned()
    }
}

/// One piece of one-off work.
#[derive(Debug)]
pub struct Task {
    id: TaskId,
    kind: TaskKind,
    status: TaskStatus,
    note: Option<String>,
    /// Set when it is cancelled, for its thread to look at.
    stop: Arc<AtomicBool>,
    /// The book generation it ended in, once it has.
    ended_in: u64,
}

impl Task {
    /// What it is listed under.
    #[must_use]
    pub const fn id(&self) -> TaskId {
        self.id
    }

    /// What its kind is called.
    #[must_use]
    pub fn kind_label(&self) -> String {
        match self.kind {
            TaskKind::Fetch { .. } => t!("jobs.kind.fetch"),
            TaskKind::Export { .. } => t!("jobs.kind.export"),
            TaskKind::Import { .. } => t!("jobs.kind.import"),
            TaskKind::Dictionary { .. } => t!("jobs.kind.dictionary"),
            TaskKind::Follow { .. } => t!("jobs.kind.follow"),
            TaskKind::Piece { .. } => t!("jobs.kind.piece"),
            TaskKind::Refresh { .. } => t!("jobs.kind.refresh"),
        }
        .into_owned()
    }

    /// Its row on the board: what it works on, its kind, where it stands
    /// and how far it has got.
    #[must_use]
    pub fn cells(&self) -> [String; 4] {
        let named = match &self.kind {
            TaskKind::Fetch { url } | TaskKind::Follow { url } => url.clone(),
            TaskKind::Export { to } => file_named(to),
            TaskKind::Import { from } | TaskKind::Dictionary { from } => file_named(from),
            TaskKind::Piece { what } => called(*what),
            TaskKind::Refresh { feeds: 1 } => t!("jobs.refresh.one", count = 1).into_owned(),
            TaskKind::Refresh { feeds } => t!("jobs.refresh.other", count = feeds).into_owned(),
        };
        [
            named,
            self.kind_label(),
            self.status.label(),
            self.note.clone().unwrap_or_default(),
        ]
    }
}

/// A file as a row names it, which is its name without the directories
/// above it: the column is the narrow one.
fn file_named(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Every task this session started, oldest first, and how many books it
/// has opened: what ended before the book being read was opened is no
/// longer listed.
#[derive(Debug, Default, Resource)]
pub struct Tasks {
    listed: Vec<Task>,
    next: u64,
    generation: u64,
}

impl Tasks {
    /// Lists `kind` as running, and answers what it is listed under. A
    /// cancel is read by [`Self::is_running`].
    pub fn start(&mut self, kind: TaskKind) -> TaskId {
        self.start_stoppable(kind).0
    }

    /// Lists `kind` as running, and answers what it is listed under and
    /// the stop its thread looks at, which cancelling it sets: for a thread
    /// that can stop part way.
    pub fn start_stoppable(&mut self, kind: TaskKind) -> (TaskId, Arc<AtomicBool>) {
        let id = TaskId(self.next);
        self.next += 1;
        let stop = Arc::<AtomicBool>::default();
        self.listed.push(Task {
            id,
            kind,
            status: TaskStatus::Running,
            note: None,
            stop: stop.clone(),
            ended_in: 0,
        });
        (id, stop)
    }

    /// Every task listed, oldest first: those still working, and those
    /// that ended over the book being read.
    pub fn rows(&self) -> impl Iterator<Item = &Task> {
        self.listed
            .iter()
            .filter(|task| task.status == TaskStatus::Running || task.ended_in == self.generation)
    }

    /// Whether `id` is still working.
    #[must_use]
    pub fn is_running(&self, id: TaskId) -> bool {
        self.listed
            .iter()
            .any(|task| task.id == id && task.status == TaskStatus::Running)
    }

    /// Every task still working.
    pub fn running(&self) -> impl Iterator<Item = &Task> {
        self.listed
            .iter()
            .filter(|task| task.status == TaskStatus::Running)
    }

    /// Says how far `id` has got.
    pub fn note(&mut self, id: TaskId, note: String) {
        if let Some(task) = self.listed.iter_mut().find(|task| task.id == id) {
            task.note = Some(note);
        }
    }

    /// Ends `id` as `status`, unless it has ended already: a cancelled
    /// task whose thread answers late stays cancelled.
    pub fn end(&mut self, id: TaskId, status: TaskStatus) {
        if let Some(task) = self
            .listed
            .iter_mut()
            .find(|task| task.id == id && task.status == TaskStatus::Running)
        {
            task.status = status;
            task.ended_in = self.generation;
        }
    }

    /// Stops `id`, setting the stop its thread looks at.
    pub fn cancel(&mut self, id: TaskId) {
        if let Some(task) = self.listed.iter().find(|task| task.id == id) {
            task.stop.store(true, Ordering::Relaxed);
        }
        self.end(id, TaskStatus::Cancelled);
    }

    /// Starts listing over a newly opened book: what has ended is no
    /// longer listed, and what is still running is still the reader's to
    /// watch.
    pub const fn next_book(&mut self) {
        self.generation += 1;
    }
}

#[cfg(test)]
mod tests;

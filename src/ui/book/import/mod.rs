//! Filling the caches from what a book carries of its own.
//!
//! The other end of the export: a book saved with its narration plays
//! anywhere and one saved with its English reads anywhere, and this is
//! what makes both true here without a graphics card. Every answer the
//! file states lands under the name this session would have given it, so
//! a sentence a book already answers for is never asked about again.
//!
//! On a thread, and for the reason the export is: a novel's narration is
//! gigabytes of copying, and a reader is meant to be reading while it
//! happens. Clips arrive one at a time and the page undims the sentences
//! they answer for as they land.
//!
//! What the reader is told is what landed, which is the depositor's answer
//! rather than the file's count: a book reopened states every pair it
//! always did, and none of them is news. The same answer is what keeps a
//! reopening cheap - a sentence already held is passed over before its
//! clip is read, so the second opening of a book costs its text.
//!
//! The English is read whether or not this session keeps a directory,
//! since the cache holds every translation in memory anyway; the audio
//! is not, a book's worth of it being gigabytes with nowhere to go.
//!
//! It is a task in the jobs, started whenever a book is opened from
//! an EPUB. Cancelling sets the task's stop, which the walk looks at before
//! each answer, and what landed before stays landed.

#[cfg(test)]
mod round_trip;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::client::device::outlived_here;
use crate::client::files;
use crate::client::wake::{self, Waking};
use crate::epub::{Imported, Opened, Wanted};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use rust_i18n::t;

use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::{TaskId, TaskKind, TaskStatus, Tasks};
use crate::ui::voice::cache::{
    Caches, ClipCache, Depositor, TranslationCache, TranslationDepositor,
};

/// What the thread says as it goes.
enum Landed {
    /// A clip is on disk under this name, so the cache holds its sentence.
    Clip(u64),
    /// A sentence's English, `stored` saying whether it was written down
    /// as well as taken - a session keeping no directory holds it and no
    /// more.
    English {
        sentence: String,
        english: String,
        stored: bool,
    },
    /// Nothing more is coming, and this is what landed.
    Done(Found),
}

/// What an import took, counted apart by kind: they are separate answers,
/// and a book may carry either without the other.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Found {
    clips: Imported,
    english: Imported,
}

/// The file this book was opened from, where that file may carry audio.
///
/// A pasted text and a plain text file carry none, so they name nothing
/// here and nothing is opened looking for it.
#[derive(Debug, Default, Resource)]
pub struct Narration {
    pub from: Option<PathBuf>,
}

/// An import under way.
///
/// The receiver is behind a `Mutex` because a resource must be `Sync` and
/// a channel's receiving half is not, which is what the export's replies
/// and the voice's both sit behind.
#[derive(Debug, Resource)]
pub struct Importing {
    heard: Mutex<Receiver<Landed>>,
    task: TaskId,
    /// Answers taken so far, which the task's row counts.
    landed: usize,
}

impl Importing {
    /// The task this import is listed as, which is what cancels it.
    #[must_use]
    pub const fn task(&self) -> TaskId {
        self.task
    }
}

/// Starts reading whatever a book carries of its own - the audio of it,
/// and the English of it - each time a book names a file that may.
///
/// An import still running for the book before is cancelled first, its
/// book having been put down, whether or not the new one names a file.
/// Nothing is started for a book that names none. A session keeping no
/// clip directory reads no audio, a book's worth of it being gigabytes
/// that would be let go as fast as they arrived; its English is read
/// anyway, since the cache holds every translation in memory whether or
/// not there is anywhere to write one.
pub fn start_import(
    narration: Res<Narration>,
    (clips, translations): (Res<ClipCache>, Res<TranslationCache>),
    (running, mut tasks): (Option<Res<Importing>>, ResMut<Tasks>),
    mut commands: Commands,
) {
    if !narration.is_changed() {
        return;
    }
    if let Some(running) = running {
        tasks.cancel(running.task);
    }
    let Some(from) = narration.from.clone() else {
        return;
    };
    let (clips, english) = (clips.depositor(), translations.depositor());
    let (task, stop) = tasks.start_stoppable(TaskKind::Import { from: from.clone() });
    let (says, heard) = wake::channel();
    let spawned = std::thread::Builder::new()
        .name("langdu-import".to_owned())
        .spawn(move || {
            outlived_here();
            let found = fill(&from, clips, english, &says, &stop);
            let _ = says.send(Landed::Done(found));
        });
    match spawned {
        Ok(_) => commands.insert_resource(Importing {
            heard: Mutex::new(heard),
            task,
            landed: 0,
        }),
        Err(_) => tasks.end(task, TaskStatus::Failed),
    }
}

/// Reads whatever the book at `from` carries of its own into the caches,
/// saying what landed as it lands, until `stop` is set.
///
/// `clips` is `None` for a session with nowhere to put one, which reads
/// no audio at all.
///
/// The file is opened once and both halves are asked of that, a book's
/// container being what parsing it twice would parse twice.
///
/// What comes back counts deposits rather than pairs: an answer the cache
/// already holds, and one it cannot read back, are both sentences this
/// import did not fill.
fn fill(
    from: &Path,
    clips: Option<Depositor>,
    english: TranslationDepositor,
    says: &Waking<Landed>,
    stop: &AtomicBool,
) -> Found {
    let Ok(file) = files::open(from) else {
        return Found::default();
    };
    let Ok(book) = Opened::read(file) else {
        return Found::default();
    };
    Found {
        clips: clips.map_or_else(Imported::default, |clips| {
            fill_clips(&book, clips, says, stop)
        }),
        english: fill_english(&book, english, says, stop),
    }
}

/// What an import filled, out of what the file stated and what the
/// depositor made of it.
const fn tallied(stated: Imported, landed: usize, refused: usize) -> Imported {
    Imported {
        paired: landed,
        skipped: stated.skipped + refused,
    }
}

/// The audio half, where this session has anywhere to keep it.
fn fill_clips(
    book: &Opened,
    depositor: Depositor,
    says: &Waking<Landed>,
    stop: &AtomicBool,
) -> Imported {
    let mut landed = 0;
    let mut refused = 0;
    // The reader asks two questions at two moments and the same depositor
    // answers both, which is what the cell is for; they never overlap.
    let depositor = RefCell::new(depositor);
    let found = book.narration_stoppable(
        |sentence| {
            if stop.load(Ordering::Relaxed) {
                Wanted::Stop
            } else {
                depositor.borrow().wants(sentence).into()
            }
        },
        |narrated| match depositor
            .borrow_mut()
            .deposit(&narrated.sentence, &narrated.audio)
        {
            Some(name) => {
                landed += 1;
                let _ = says.send(Landed::Clip(name));
            }
            None => refused += 1,
        },
    );

    tallied(found, landed, refused)
}

/// The English half, read from the same file and always, until stopped.
fn fill_english(
    book: &Opened,
    depositor: TranslationDepositor,
    says: &Waking<Landed>,
    stop: &AtomicBool,
) -> Imported {
    let mut landed = 0;
    let mut refused = 0;
    let depositor = RefCell::new(depositor);
    let found = book.translation(
        |sentence| !stop.load(Ordering::Relaxed) && depositor.borrow().wants(sentence),
        |translated| match depositor
            .borrow_mut()
            .deposit(&translated.sentence, &translated.english)
        {
            Some(stored) => {
                landed += 1;
                let _ = says.send(Landed::English {
                    sentence: translated.sentence,
                    english: translated.english,
                    stored,
                });
            }
            None => refused += 1,
        },
    );

    tallied(found, landed, refused)
}

/// Takes what the import has landed, counts it on its task, and says what
/// it found once it is done; a cancelled import, its stop already set, is
/// let go of.
///
/// The cache is written only where a clip actually arrived: the borrow is
/// what marks it changed, and a page that redraws its dimming sixty times
/// a second would be paying for an import that had nothing left to give.
/// The task is the same, written only where something landed.
pub fn settle_import(
    importing: Option<ResMut<Importing>>,
    (mut caches, mut tasks): (Caches, ResMut<Tasks>),
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) {
    let Some(mut importing) = importing else {
        return;
    };
    if !tasks.is_running(importing.task) {
        commands.remove_resource::<Importing>();
        return;
    }
    let task = importing.task;
    let (landed, heard) = match importing.heard.get_mut() {
        Ok(heard) => take_landed(heard, &mut caches),
        Err(_) => (0, Heard::Gone),
    };
    importing.landed += landed;
    if landed > 0 {
        let count = importing.landed;
        tasks.note(task, t!("jobs.landed", count = count).into_owned());
    }
    match heard {
        Heard::Still => return,
        Heard::Ended(found) => {
            tracing::info!(clips = ?found.clips, english = ?found.english, "an import ended");
            tasks.end(task, TaskStatus::Done);
            if let Some(said) = told(found) {
                toasts.say(said);
            }
        }
        // A thread that hung up without a word, which only a panic does.
        Heard::Gone => tasks.end(task, TaskStatus::Failed),
    }
    commands.remove_resource::<Importing>();
}

/// How far an import has been heard to have got.
enum Heard {
    /// Still going.
    Still,
    /// Done, having found this.
    Ended(Found),
    /// Gone without a word.
    Gone,
}

/// Puts what has arrived into the caches, and answers how many answers
/// landed and how far the import has got.
fn take_landed(heard: &Receiver<Landed>, caches: &mut Caches) -> (usize, Heard) {
    let mut landed = 0;
    loop {
        match heard.try_recv() {
            Ok(Landed::Clip(name)) => caches.deposited_clip(name),
            Ok(Landed::English {
                sentence,
                english,
                stored,
            }) => caches.deposited_english(sentence, english, stored),
            Ok(Landed::Done(found)) => return (landed, Heard::Ended(found)),
            Err(TryRecvError::Disconnected) => return (landed, Heard::Gone),
            Err(TryRecvError::Empty) => return (landed, Heard::Still),
        }
        landed += 1;
    }
}

/// What an import is worth saying, which is nothing unless it filled
/// something: a book carrying neither, and one whose every answer this
/// session already had, are both a reader opening a book.
fn told(found: Found) -> Option<String> {
    let clips = match found.clips.paired {
        0 => None,
        1 => Some(t!("import.clips.one", count = 1)),
        count => Some(t!("import.clips.other", count = count)),
    };
    let english = match found.english.paired {
        0 => None,
        1 => Some(t!("import.translations.one", count = 1)),
        count => Some(t!("import.translations.other", count = count)),
    };
    let took = [clips, english].into_iter().flatten().collect::<Vec<_>>();
    if took.is_empty() {
        return None;
    }
    let took = t!("import.took", what = took.join(&t!("list.separator")));
    Some(match found.clips.skipped + found.english.skipped {
        0 => took.into_owned(),
        1 => t!("import.skipped.one", took = took, count = 1).into_owned(),
        skipped => t!("import.skipped.other", took = took, count = skipped).into_owned(),
    })
}

/// What the thread would have sent, for a test that drives this without
/// one, listed in `tasks`.
#[cfg(test)]
fn landing(clips: &[u64], english: &[(&str, &str)], found: Found, tasks: &mut Tasks) -> Importing {
    let (says, heard) = std::sync::mpsc::channel();
    for name in clips {
        let _ = says.send(Landed::Clip(*name));
    }
    for (sentence, said) in english {
        let _ = says.send(Landed::English {
            sentence: (*sentence).to_owned(),
            english: (*said).to_owned(),
            stored: false,
        });
    }
    let _ = says.send(Landed::Done(found));
    Importing {
        heard: Mutex::new(heard),
        task: tasks.start(TaskKind::Import {
            from: PathBuf::from("book.epub"),
        }),
        landed: 0,
    }
}

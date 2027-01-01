//! A book spoken into the cache and written out, with no screen: what
//! `langdu export` does.
//!
//! The queue is the reader's own, asked the same way, so a book exported
//! here and one read aloud in the terminal speak their sentences in the
//! same order and keep their clips under the same names. What the cache
//! already holds is never asked for again, which is what makes an export
//! that was stopped part way resume where it was left.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::epub::Written;
use crate::reader::{Book, Reader};
use rust_i18n::t;

use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::export::{Carrying, beside, carry};
use crate::client::kept;
use crate::client::open::{load_book, source_of};
use crate::client::paths::cache_dir;
use crate::client::queue::job::title_of;
use crate::client::queue::jobs::{JobKind, Jobs};
use crate::client::queue::kept::Kept;
use crate::client::session::{self, VoiceSettings};
use crate::client::shelf::{Shelved, dictionaries_dir, load_reader};
use crate::client::voice::{Speech, VoiceState};

/// What `langdu export` is asked to do.
#[derive(Debug, Clone)]
pub struct ExportSettings {
    /// The book, page or text to speak and write.
    pub book: PathBuf,
    /// Where the audio EPUB goes, or beside the book.
    pub to: Option<PathBuf>,
    /// The CC-CEDICT file the voice is handed for its Simplified words; the
    /// one built in where none is named.
    pub dictionary: Option<PathBuf>,
    /// The dictionaries the reader looks words up in, whose headwords are
    /// what its words are timed by.
    pub dictionaries: Vec<Shelved>,
    /// The voice, and the translator beside it.
    pub voice: VoiceSettings,
    /// Whether each chapter's English is asked for too.
    pub translate: bool,
}

/// What happened along the way, for whoever is watching to be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// A chapter is spoken for, or translated.
    Finished(String),
    /// A chapter could not be, the model working it having gone.
    Failed(String),
    /// A pass failed with something to say, the voice going on.
    Trouble(String),
}

/// What an export wrote, and what it could not speak.
#[derive(Debug)]
pub struct Exported {
    /// Where the book went.
    pub to: PathBuf,
    /// What the archive carries.
    pub written: Written,
    /// The chapters a model gave up on.
    pub failed: Vec<String>,
}

/// The reader the voice and the timings go through, with whatever the list
/// left out told as trouble.
fn reader_of(
    settings: &ExportSettings,
    told: &mut impl FnMut(Progress),
) -> Result<Arc<Reader>, String> {
    let (reader, left_out) = load_reader(
        settings.dictionary.as_deref(),
        &settings.dictionaries,
        &dictionaries_dir(),
        Some(&cache_dir()),
    )
    .map_err(|why| match settings.dictionary {
        Some(_) => format!("{why}\n{}", t!("open.dictionary-hint")),
        None => why,
    })?;
    for notice in left_out {
        told(Progress::Trouble(notice));
    }
    Ok(Arc::new(reader))
}

/// The book at `path`, and where it goes, `to` where that is named: a copy
/// among `copies` is read as the book it keeps, and written where a page is,
/// not beside the copy.
///
/// Only one named by its path is: a page is fetched as it is now, and no
/// copy is left of it for the reader to find.
fn asked_for(
    (path, to): (&Path, Option<&Path>),
    copies: &kept::Kept,
) -> Result<(Book, PathBuf), String> {
    let copies = copies.holds(path).then_some(copies);
    let book = load_book(path, copies, true)?.book;
    let to = to.map_or_else(|| beside(source_of(path, copies), &book), Path::to_owned);
    Ok((book, to))
}

/// Speaks what the cache lacks of a book, translates it if asked, and
/// writes it out as an audio EPUB.
///
/// # Errors
///
/// The dictionary or the book will not open, `--translate` was asked for
/// with no translator, the voice will not load, or the archive will not
/// write.
pub fn run(settings: &ExportSettings, mut told: impl FnMut(Progress)) -> Result<Exported, String> {
    let checkpoints = session::checkpoints(&settings.voice)?;
    if settings.translate && !checkpoints.has_translator() {
        return Err(t!(
            "export.no-translator",
            path = settings.voice.translator.display()
        )
        .into_owned());
    }
    let reader = reader_of(settings, &mut told)?;
    let (book, to) = asked_for(
        (&settings.book, settings.to.as_deref()),
        &kept::Kept::in_data(),
    )?;

    let narrator = session::narrator(&checkpoints);
    let (mut clips, mut translations) = session::caches(
        Some(cache_dir()),
        checkpoints.voice,
        &narrator,
        &settings.voice.translator,
    );
    crate::client::device::watch_panics();
    let (mut speech, thread) = Speech::spawn(
        checkpoints,
        reader,
        settings.voice.cpu,
        settings.voice.batch.map(usize::from),
    );
    let driven = drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        settings.translate,
        told,
    );
    thread.stop();
    let failed = driven?;
    let carrying = Carrying::new(book, narrator, &clips, &translations, to.clone());
    let written = carry(carrying, &AtomicBool::new(false), |_, _| {})?;
    Ok(Exported {
        to,
        written,
        failed,
    })
}

/// Asks the voice for everything the book lacks until nothing is left to
/// ask, keeping what comes back, and answers with the chapters a model gave
/// up on.
///
/// # Errors
///
/// The voice would not load, or the thread went before it was done.
fn drive(
    book: &Book,
    speech: &mut Speech,
    (clips, translations): (&mut ClipCache, &mut TranslationCache),
    translate: bool,
    mut told: impl FnMut(Progress),
) -> Result<Vec<String>, String> {
    let mut jobs = queued(book, translate);
    let mut failed = Vec::new();
    loop {
        let taken = speech.take_replies();
        if !taken.is_empty() {
            speech.keep(taken, clips, translations);
        }
        if let VoiceState::Failed(why) = speech.state() {
            return Err(why.clone());
        }
        if let Some(trouble) = speech.take_trouble() {
            told(Progress::Trouble(trouble));
        }
        let kept = Kept {
            clips,
            translations,
        };
        for title in jobs.fail_unanswerable(speech.state(), speech.translator(), &kept) {
            told(Progress::Failed(title.clone()));
            failed.push(title);
        }
        if !matches!(speech.state(), VoiceState::Ready) || !speech.is_idle() {
            speech.keep(speech.wait_reply(), clips, translations);
            continue;
        }
        let next = jobs.next_batch(&kept, None, speech.batch());
        if next.is_some_and(|(_, batch)| kept.is_behind(&batch)) {
            clips.catch_up();
            translations.catch_up();
        }
        let kept = Kept {
            clips,
            translations,
        };
        for title in jobs.settle_pass(&kept) {
            told(Progress::Finished(title));
        }
        let Some((id, batch)) = jobs.next_batch(&kept, None, speech.batch()) else {
            return Ok(failed);
        };
        let asked = speech.ask(batch);
        // Refused only by a thread that has gone, which the next look
        // reports: what no model would answer was failed above.
        if !asked.is_empty() {
            jobs.started(id, asked);
        }
    }
}

/// Every chapter's speaking, and its translating if asked, in book order.
fn queued(book: &Book, translate: bool) -> Jobs {
    let mut jobs = Jobs::default();
    for (at, chapter) in book.chapters.iter().enumerate() {
        let title = title_of(chapter, at);
        jobs.queue(at, JobKind::Speak, &title, &chapter.text);
        if translate {
            jobs.queue(at, JobKind::Translate, &title, &chapter.text);
        }
    }
    jobs
}

#[cfg(test)]
mod tests;

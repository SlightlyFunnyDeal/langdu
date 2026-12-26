//! Writing a book back out as an EPUB with the audio and the English the
//! caches hold.
//!
//! The file is written beside its name and moved onto it, so a half
//! written export never wears the name a reader would go looking for -
//! the same rule the clip cache keeps, for the same reason. Each export
//! has a file of its own, and one an interrupted export left is removed by
//! the next to the same place.

pub mod headless;
#[cfg_attr(target_arch = "wasm32", path = "partial/page.rs")]
mod partial;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::common::clip::opus::MEDIA_TYPE;
use crate::epub::{Answers, AudioSource, Credits, Narration, Narrator, Written, write_book};
use crate::reader::{Book, split_sentences};
use rust_i18n::t;

use crate::client::cache::{ClipCache, Located, Source, Sourced, TranslationCache};
use crate::client::files;
use partial::Partial;

/// What an export is called when it is derived from the book's own file.
const SUFFIX: &str = "audio.epub";

/// What a title cannot hold and still name one file in the working
/// directory, and what stands in for it.
const PATH_SEPARATORS: [char; 2] = ['/', '\\'];
const SEPARATOR_STANDIN: &str = "-";

/// How much of the archive is gathered before it reaches the file.
const WRITE_BUFFER: usize = 1 << 18;

/// Everything writing the archive takes, owned, so that it can be written
/// on a thread of its own.
pub struct Carrying {
    /// The book to write.
    pub book: Book,
    /// Who read it and who translated it.
    pub credits: Credits,
    /// Where every sentence the clips answer for can be found, named
    /// rather than read.
    pub located: HashMap<String, Located>,
    /// The same for the English, which is read on the thread rather than
    /// here: a novel's is thousands of small files.
    pub englished: HashMap<String, Sourced>,
    /// Where the archive goes.
    pub to: PathBuf,
}

impl Carrying {
    /// What writing `book` to `to` takes: who read it, what keyed its
    /// English, and where the caches hold every answer it was given.
    #[must_use]
    pub fn new(
        book: Book,
        narrator: Narrator,
        clips: &ClipCache,
        translations: &TranslationCache,
        to: PathBuf,
    ) -> Self {
        let (located, englished) = locate_all(&book, clips, translations);
        Self {
            credits: Credits {
                narrator,
                // What keyed the English is what a saved book says made it.
                translator: Some(translations.keyed_by().to_owned()),
            },
            book,
            located,
            englished,
            to,
        }
    }
}

/// Where every answer the book has been given is, asked of the caches
/// without opening anything.
fn locate_all(
    book: &Book,
    clips: &ClipCache,
    translations: &TranslationCache,
) -> (HashMap<String, Located>, HashMap<String, Sourced>) {
    let mut located = HashMap::new();
    let mut englished = HashMap::new();
    // A Chinese novel repeats a short line hundreds of times, and a
    // sentence neither cache answers for is recorded nowhere else.
    let mut asked = std::collections::HashSet::new();
    for chapter in &book.chapters {
        for span in split_sentences(&chapter.text) {
            let sentence = &chapter.text[span];
            if !asked.insert(sentence) {
                continue;
            }
            if let Some(found) = clips.locate(sentence) {
                located.insert(sentence.to_owned(), found);
            }
            if let Some(found) = translations.locate(sentence) {
                englished.insert(sentence.to_owned(), found);
            }
        }
    }
    (located, englished)
}

/// Writes the archive beside its name and moves it onto it, telling
/// `told` how many located sentences have their clip, out of them all.
///
/// `stop` is looked at before each clip is opened and on every write, and
/// an export it stops writes no archive.
///
/// # Errors
///
/// That the export was stopped, once `stop` is set, leaving nothing
/// behind; or what refused, where the directory, the file or the archive
/// could not be written.
pub fn carry(
    carrying: Carrying,
    stop: &AtomicBool,
    told: impl FnMut(usize, usize),
) -> Result<Written, String> {
    let Carrying {
        book,
        credits,
        located,
        englished,
        to,
    } = carrying;
    let failed = |why: std::io::Error| why.to_string();
    let stopped = || t!("export.stopped").into_owned();

    let ready = opened(located, englished, stop, told).ok_or_else(stopped)?;
    let mut partial = Partial::start(&to).map_err(failed)?;
    let written = write_book(
        book,
        &credits,
        ready,
        // The container copies a clip through in small blocks, each its own
        // write against a bare file, and a book of them is gigabytes.
        std::io::BufWriter::with_capacity(
            WRITE_BUFFER,
            Stoppable {
                into: &mut partial,
                stop,
            },
        ),
    );
    let whole = if stop.load(Ordering::Relaxed) {
        Err(stopped())
    } else {
        written.map_err(|why| why.to_string())
    };
    match whole {
        Ok(written) => partial.finish(&to).map(|()| written).map_err(failed),
        Err(why) => {
            partial.abandon();
            Err(why)
        }
    }
}

/// A writer that refuses every write once the export is stopped, which is
/// what ends a copy of gigabytes part way.
struct Stoppable<'a, W> {
    into: &'a mut W,
    stop: &'a AtomicBool,
}

impl<W: Write> Write for Stoppable<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(std::io::Error::other(t!("export.stopped").into_owned()));
        }
        self.into.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.into.flush()
    }
}

/// Every located clip opened once, which is where the headers are read:
/// `stop` is looked at before each located sentence, answering nothing once
/// it is set, and `told` hears of each sentence settled.
///
/// Once per clip rather than once per sentence reading from it: a Chinese
/// novel repeats a short line hundreds of times, and each of those would
/// otherwise be another open of one file.
fn opened(
    located: HashMap<String, Located>,
    englished: HashMap<String, Sourced>,
    stop: &AtomicBool,
    mut told: impl FnMut(usize, usize),
) -> Option<Ready> {
    let mut clips: HashMap<String, (Option<AudioSource>, Duration)> = HashMap::new();
    let mut names = HashMap::with_capacity(located.len());

    let total = located.len();
    for (at, (sentence, found)) in located.into_iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        if !clips.contains_key(&found.name)
            && let Some((source, lasting)) = found.open()
        {
            let audio = match source {
                Source::File(at) => AudioSource::File(at),
                Source::Bytes(bytes) => AudioSource::Memory(bytes),
            };
            clips.insert(found.name.clone(), (Some(audio), lasting));
        }
        if clips.contains_key(&found.name) {
            names.insert(sentence, found.name);
        }
        told(at + 1, total);
    }
    Some(Ready {
        names,
        clips,
        englished,
    })
}

/// Every sentence's clip, opened and ready to hand over.
struct Ready {
    names: HashMap<String, String>,
    /// What each clip is, and how long it sounds for. The audio is taken
    /// the first time it is asked for, since the archive carries one file
    /// however many sentences read from it and every later asker only has
    /// to name it.
    clips: HashMap<String, (Option<AudioSource>, Duration)>,
    /// Where each sentence's English is, opened as it is asked for: a
    /// stored one is a file this reads, so nothing is read before the
    /// archive asks for it.
    englished: HashMap<String, Sourced>,
}

impl Answers for Ready {
    fn narration(&mut self, sentence: &str) -> Option<Narration> {
        let name = self.names.get(sentence)?.clone();
        let (audio, lasting) = self.clips.get_mut(&name)?;
        let duration = *lasting;
        let audio = audio
            .take()
            .unwrap_or_else(|| AudioSource::Memory(Vec::new()));
        Some(Narration {
            name,
            media_type: MEDIA_TYPE.to_owned(),
            audio,
            duration,
        })
    }

    /// Read the first time a sentence asks and kept afterwards, since a
    /// sentence occurring twice is two spans of the text and wants its
    /// English at both - the way one clip is pointed at twice. A file
    /// that will not read is dropped rather than reached for again.
    fn translation(&mut self, sentence: &str) -> Option<String> {
        let english = self.englished.remove(sentence)?.open()?;
        self.englished
            .insert(sentence.to_owned(), Sourced::Held(english.clone()));
        Some(english)
    }
}

/// What an export is called when the reader named no path: the book's own
/// file with a second extension, else what the book calls itself.
#[must_use]
pub fn beside(source: Option<&Path>, book: &Book) -> PathBuf {
    if let Some(source) = source {
        return source.with_extension(SUFFIX);
    }
    let title = book.title.trim();
    let unnamed = t!("export.unnamed");
    let named = if title.is_empty() { &unnamed } else { title };
    let named = named.replace(PATH_SEPARATORS, SEPARATOR_STANDIN);
    PathBuf::from(format!("{named}.{SUFFIX}"))
}

/// What an export written to `to` says it carried.
#[must_use]
pub fn done_message(to: &Path, written: &Written) -> String {
    let path = files::called(to);
    let (narrated, sentences, translated) =
        (written.narrated, written.sentences, written.translated);
    if sentences == 1 {
        t!(
            "export.done.one",
            path = path,
            narrated = narrated,
            sentences = sentences,
            translated = translated
        )
        .into_owned()
    } else {
        t!(
            "export.done.other",
            path = path,
            narrated = narrated,
            sentences = sentences,
            translated = translated
        )
        .into_owned()
    }
}

//! The saved words on disk: the file the list is kept in between sessions,
//! and the export Anki imports.
//!
//! An export is two things side by side: the text file, and a folder of the
//! clips its cards name, since a text import carries no audio of its own and
//! a reader copies the folder's files into Anki's media folder themselves.

use std::io;
use std::path::{Path, PathBuf};

use crate::common::saved::Words;
use crate::common::saved::anki::{self, Card};

use crate::client::cache::{Located, Source};
use crate::client::paths::data_dir;

/// What the list's file is called, among what a reader brought in.
const WORDS_FILE: &str = "words.tsv";

/// What an export is called when the reader named no path.
pub const EXPORT_NAME: &str = "langdu-words.tsv";

/// What the folder of clips adds to the export's own name.
const MEDIA_SUFFIX: &str = "-media";

/// What every clip's name opens with. Anki's media folder is one flat
/// folder shared by every deck, so a name says whose it is.
const MEDIA_PREFIX: &str = "langdu-";

/// What a file half written is called until it is whole.
const UNFINISHED: &str = "tsv.part";

/// Where the list is kept, beside the dictionaries.
#[must_use]
pub fn words_file() -> PathBuf {
    data_dir().join(WORDS_FILE)
}

/// The list `file` holds; none yet is an empty one.
///
/// # Errors
///
/// The file is there and cannot be read. A caller must not then write an
/// empty list over it.
pub fn load(file: &Path) -> io::Result<Words> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Words::parsed(&text)),
        Err(none) if none.kind() == io::ErrorKind::NotFound => Ok(Words::default()),
        Err(why) => Err(why),
    }
}

/// Writes the list to `file`, whole or not at all: it is written beside
/// itself and moved over, so a write cut short leaves the list as it was.
///
/// # Errors
///
/// The folder cannot be made, or the file written or moved.
pub fn store(file: &Path, words: &Words) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let unfinished = file.with_extension(UNFINISHED);
    std::fs::write(&unfinished, words.rendered())?;
    std::fs::rename(unfinished, file)
}

/// Applies `change` to the list `file` holds now and writes it back,
/// answering the list and what the change did.
///
/// The file is read again rather than a session's own list written over
/// it, so a word saved by another reader open beside this one is kept.
///
/// # Errors
///
/// As [`load`] and [`store`]; nothing is written where the file would not
/// read.
pub fn rewrite<T>(file: &Path, change: impl FnOnce(&mut Words) -> T) -> io::Result<(Words, T)> {
    let mut words = load(file)?;
    let changed = change(&mut words);
    store(file, &words)?;
    Ok((words, changed))
}

/// What an export wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exported {
    /// How many of them with their sentence's audio.
    pub with_audio: usize,
    /// The folder the audio is in, where there is any.
    pub media: Option<PathBuf>,
}

/// Writes `cards` to `to` as Anki reads them, each clip that was found
/// copied into a folder beside it and named in its card.
///
/// A clip that cannot be copied costs its card the audio and nothing else.
///
/// # Errors
///
/// The text file or the folder cannot be written.
pub fn export(cards: Vec<(Card, Option<Located>)>, to: &Path) -> io::Result<Exported> {
    let media = media_beside(to);
    if cards.iter().any(|(_, clip)| clip.is_some()) {
        std::fs::create_dir_all(&media)?;
    }
    let cards: Vec<Card> = cards
        .into_iter()
        .map(|(card, clip)| Card {
            audio: clip.and_then(|clip| copied(&clip, &media)),
            ..card
        })
        .collect();
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(to, anki::rendered(&cards))?;
    let with_audio = cards.iter().filter(|card| card.audio.is_some()).count();
    Ok(Exported {
        with_audio,
        media: (with_audio > 0).then_some(media),
    })
}

/// The folder an export's clips go in: its own name without the
/// extension, and [`MEDIA_SUFFIX`].
fn media_beside(to: &Path) -> PathBuf {
    let mut name = to.file_stem().unwrap_or_default().to_owned();
    name.push(MEDIA_SUFFIX);
    to.with_file_name(name)
}

/// Copies `clip` into `media`, answering the name it has there.
fn copied(clip: &Located, media: &Path) -> Option<String> {
    let name = format!("{MEDIA_PREFIX}{}", clip.name);
    let to = media.join(&name);
    let (source, _) = clip.open()?;
    let written = match source {
        Source::File(from) => std::fs::copy(from, &to).map(drop),
        Source::Bytes(bytes) => std::fs::write(&to, bytes),
    };
    if let Err(why) = &written {
        tracing::warn!(file = %to.display(), %why, "a saved word's audio was not copied");
    }
    written.is_ok().then_some(name)
}

#[cfg(test)]
mod tests;

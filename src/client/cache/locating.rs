//! Where a clip is, for something that is going to write it out rather
//! than play it.
//!
//! Apart from the cache above it because it answers a different question:
//! not what a sentence sounds like, but where the bytes that say so can be
//! found. An export walks a whole book asking this, and a novel's clips
//! are gigabytes, so the answer is a name wherever there is a file to
//! name.
//!
//! Two steps rather than one, and the split is the point: [`ClipCache::locate`]
//! runs where the reader is and opens nothing, and [`Located::open`] runs
//! wherever the writing does. Nothing outside reaches a clip's file
//! itself - that stays the cache's, as it is for playing one.
//!
//! A sentence's English is found the same way, as a [`Sourced`].

use std::path::PathBuf;
use std::time::Duration;

use crate::client::cache::disk::duration_of;
use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::files::read_text;

/// Where a clip an export is carrying can be found.
#[derive(Debug)]
pub struct Located {
    /// What the clip's file is called, which is what an archive names it
    /// too, so that a sentence occurring twice is carried once.
    pub name: String,
    audio: Audio,
}

/// A clip named rather than read, or one this session alone holds.
#[derive(Debug)]
enum Audio {
    /// The file holding it, which nothing has opened yet.
    Stored(PathBuf),
    /// The clip itself, for a session with no directory to name. What is
    /// taken is what a writer asks for and no more: the samples beside it
    /// are half a megabyte a sentence and nothing here plays one.
    Held { encoded: Vec<u8>, lasting: Duration },
}

/// A clip's audio, ready for whatever is writing it out.
#[derive(Debug)]
pub enum Source {
    /// The file holding it, for a writer that would rather stream it than
    /// be handed it.
    File(PathBuf),
    /// The clip itself, as the bytes an archive would carry.
    Bytes(Vec<u8>),
}

impl Located {
    /// The clip's audio and how long it sounds for.
    ///
    /// This is the half that touches a file, so it is called where the
    /// writing happens rather than where the reader asked: a stored clip
    /// has its ends read for the length and its path passed on, and one
    /// only memory holds is handed over as it is kept.
    #[must_use]
    pub fn open(&self) -> Option<(Source, Duration)> {
        match &self.audio {
            Audio::Stored(at) => Some((Source::File(at.clone()), duration_of(at)?)),
            Audio::Held { encoded, lasting } => Some((Source::Bytes(encoded.clone()), *lasting)),
        }
    }
}

impl ClipCache {
    /// Where a sentence's clip is, without opening anything.
    ///
    /// The export asks this of every sentence in a book from the frame
    /// thread, so it names the file rather than reading it: a whole
    /// novel's clips are gigabytes, and what a writer needs is where they
    /// are. A clip only this session holds - which is every clip when no
    /// directory was given - comes back as what is held.
    #[must_use]
    pub fn locate(&self, sentence: &str) -> Option<Located> {
        let name = self.fingerprint(sentence);
        let audio = if let Some(at) = self.store.held_file(name) {
            Audio::Stored(at)
        } else {
            let (encoded, lasting) = match self.clips.get(sentence) {
                Some(held) => (held.encoded().to_vec(), held.lasting()),
                None => self.packed.get(sentence)?.clone(),
            };
            Audio::Held { encoded, lasting }
        };
        Some(Located {
            name: self.store.file_name(name),
            audio,
        })
    }
}

/// Where a sentence's English is, for something about to write it out.
///
/// The mirror of a clip's [`Located`], and split for the same reason:
/// naming the file is the reader's to do and opening it is the writing
/// thread's.
#[derive(Debug)]
pub enum Sourced {
    /// The English itself, which this session has in hand.
    Held(String),
    /// The file holding it, which nothing has opened yet.
    Stored(PathBuf),
}

impl Sourced {
    /// The English, reading the file where that is what it takes.
    ///
    /// Called where the writing happens rather than where the reader
    /// asked. A file that will not read is nothing to carry, the way an
    /// unreadable clip is.
    #[must_use]
    pub fn open(self) -> Option<String> {
        match self {
            Self::Held(english) => Some(english),
            Self::Stored(at) => read_text(&at).ok(),
        }
    }
}

impl TranslationCache {
    /// Where a sentence's English is, without opening anything.
    ///
    /// The export asks this of every sentence in a book from the frame
    /// thread, so a translation only the disk holds comes back as the
    /// file to read rather than as its contents: a novel's English is
    /// thousands of small files, and reading them is the export thread's
    /// work rather than a keypress's.
    #[must_use]
    pub fn locate(&self, sentence: &str) -> Option<Sourced> {
        // The stored half is the cheap question and the cheap answer both:
        // a name, where held is this whole book's English copied at once.
        if let Some(at) = self.store.held_file(self.fingerprint(sentence)) {
            return Some(Sourced::Stored(at));
        }
        self.english(sentence)
            .map(|english| Sourced::Held(english.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Source;
    use crate::client::cache::ClipCache;
    use crate::client::cache::tests::reopened;
    use crate::client::fixtures::fixture_spoken;

    /// What an export walks: a stored clip is named rather than read, so
    /// that a whole book's audio never has to be in hand at once.
    #[test]
    fn a_stored_clip_is_located_as_the_file_it_is() {
        let (dir, cache) = reopened("locate-stored", "你好", &[0.25, -0.25]);

        let found = cache.locate("你好").expect("it is held");
        let (source, lasting) = found.open().expect("it opens");
        let Source::File(at) = source else {
            panic!("a stored clip is named, not read");
        };
        assert_eq!(at, dir.join(&found.name));
        assert!(at.exists(), "and the file is there");
        assert_eq!(
            lasting,
            Duration::from_secs_f64(2.0 / 24_000.0),
            "its length is read from its two ends"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A session keeping no directory holds its clips and nothing else, so
    /// there is no file to name and the clip's own bytes are what come
    /// back - readable as the clip they would have been written as.
    #[test]
    fn a_clip_only_memory_holds_is_located_in_hand() {
        let mut cache = ClipCache::default();
        cache.insert("你好".to_owned(), fixture_spoken(&[0.5, -0.5]));

        let found = cache.locate("你好").expect("it is held");
        let (source, lasting) = found.open().expect("it opens");
        let Source::Bytes(bytes) = source else {
            panic!("nothing was written, so nothing can be named");
        };
        let read = crate::common::clip::opus::decode(bytes).expect("a clip");
        assert_eq!(read.sample_rate(), 24_000);
        assert_eq!(read.samples().len(), 2);
        assert_eq!(lasting, Duration::from_secs_f64(2.0 / 24_000.0));
    }

    #[test]
    fn a_sentence_nobody_spoke_is_located_nowhere() {
        let cache = ClipCache::default();

        assert!(cache.locate("沒說過").is_none());
    }
}

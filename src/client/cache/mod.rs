//! What has already been spoken.
//!
//! Keyed by the sentence itself rather than by where it sits in the text:
//! a span is only meaningful against the text it indexes, and importing an
//! edited version of a passage would throw away every clip. The sentence
//! is what was handed to the voice, so the sentence is what answers for it.
//!
//! Generation is sampled and unseeded, so the same sentence spoken twice is
//! two different readings. Keeping the first is what makes going back over
//! a text hear what it heard before.

mod depositing;
pub(crate) mod disk;
mod locating;
mod translation;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

use crate::common::clip::{Mark, Spoken, opus};
use crate::common::naming::clip_name;

pub use crate::client::cache::depositing::{Deposited, Depositor, TranslationDepositor};
use crate::client::cache::disk::{CLIP, Store};
pub use crate::client::cache::locating::{Located, Source, Sourced};
pub use crate::client::cache::translation::TranslationCache;
use crate::client::files;

/// How many clips are held in memory ready to be played: reading ahead walks
/// a whole text, and each second of a clip is 48 kB so held. The disk has the
/// others, or, where there is none to have them, memory does as they are
/// encoded, a twelfth as large: a clip let go for good would be asked for
/// again, and a chapter longer than this would never be finished.
const IN_MEMORY: usize = 64;

/// One sentence's audio, as a sink plays it.
#[derive(Debug)]
pub struct Clip {
    /// The audio itself.
    pub samples: Vec<f32>,
    /// Samples a second it was made at.
    pub sample_rate: u32,
    /// Where the voice was in the sentence as it spoke, if it said.
    pub marks: Vec<Mark>,
}

impl Clip {
    /// How long it sounds for, which is what places a word inside it.
    #[must_use]
    pub fn duration(&self) -> Duration {
        if self.sample_rate == 0 {
            return Duration::ZERO;
        }
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(self.sample_rate))
    }
}

impl Clip {
    /// One sentence's audio as a sink wants it, from the clip that holds
    /// it.
    #[must_use]
    pub fn of(spoken: &Spoken) -> Self {
        Self {
            samples: spoken.played(),
            sample_rate: spoken.sample_rate(),
            marks: spoken.marks().to_vec(),
        }
    }
}

/// The sentences spoken so far, in memory and on disk.
///
/// The disk half is what makes reopening a text cost nothing. It is the
/// frontend's: the library opens no file, so finding somewhere to write is
/// work that belongs here, and the directory is given rather than found, so
/// that a test names its own and nothing reaches for the environment.
#[derive(Debug)]
pub struct ClipCache {
    clips: HashMap<String, Spoken>,
    /// What is in `clips`, oldest first, so the map stays bounded.
    order: VecDeque<String>,
    /// The clips let out of `clips` that the disk does not have, encoded,
    /// and how long each sounds.
    packed: HashMap<String, (Vec<u8>, Duration)>,
    store: Store,
    /// Everything besides the words that decides how a sentence sounds.
    voice: String,
}

impl Default for ClipCache {
    /// A cache of no voice's, in memory alone.
    fn default() -> Self {
        Self::on_disk(None, String::new())
    }
}

impl ClipCache {
    /// A cache that keeps clips under `dir` between sessions.
    ///
    /// `voice` is whatever besides the words decides what a sentence sounds
    /// like - the speaker, and the checkpoint it is read from - so that
    /// changing either is a different clip rather than a wrong one.
    #[must_use]
    pub fn on_disk(dir: Option<PathBuf>, voice: String) -> Self {
        Self {
            clips: HashMap::new(),
            order: VecDeque::new(),
            packed: HashMap::new(),
            store: Store::open(dir, CLIP),
            voice,
        }
    }

    /// The same cache, keeping clips under `voice` from now on: what it
    /// holds in memory is let go, being another voice's, and what the
    /// directory holds is not read again, since every voice shares it.
    pub fn voice_as(&mut self, voice: String) {
        self.voice = voice;
        self.let_go();
    }

    /// Whether `sentence` has been spoken already, here or in a session
    /// before this one.
    #[must_use]
    pub fn holds(&self, sentence: &str) -> bool {
        self.clips.contains_key(sentence)
            || self.packed.contains_key(sentence)
            || self.store.holds(self.fingerprint(sentence))
    }

    /// Whether another langdu has spoken `sentence` since the directory was
    /// read. Asks the filesystem, so not for every frame.
    pub(in crate::client) fn has_missed(&self, sentence: &str) -> bool {
        self.store.has_missed(self.fingerprint(sentence))
    }

    /// Reads the directory again, for what another langdu has spoken and
    /// cleared since.
    pub fn catch_up(&mut self) {
        self.store.catch_up();
    }

    /// The clip that reads `sentence`, ready for the sink.
    ///
    /// Memory first, then disk, which is then held in memory. A file that
    /// cannot be read is forgotten rather than reported: the sentence goes
    /// back to being one nobody has spoken, so the next look asks the voice
    /// for it. Saying it is held while refusing to give it back would stop
    /// a reading for good - nothing would play, and nothing would be asked
    /// for either.
    pub fn get(&mut self, sentence: &str) -> Option<Clip> {
        if let Some(kept) = self.clips.get(sentence) {
            return Some(Clip::of(kept));
        }
        let encoded = match self.packed.remove(sentence) {
            Some((encoded, _)) => Some(encoded),
            None => files::read(&self.file_for(sentence)?).ok(),
        };
        let Some(kept) = encoded.and_then(opus::decode) else {
            self.forget(sentence);
            return None;
        };
        let clip = Clip::of(&kept);
        self.keep(sentence.to_owned(), kept);
        Some(clip)
    }

    /// Keeps what a voice just said, in memory and on disk.
    pub fn insert(&mut self, sentence: String, spoken: Spoken) {
        let name = self.fingerprint(&sentence);
        self.store.write(name, spoken.encoded());
        self.keep(sentence, spoken);
    }

    /// What `sentence` by `voice` sounds like, which need not be the voice
    /// in use, from disk alone: memory holds the voice in use's.
    #[must_use]
    pub fn get_as(&self, voice: &str, sentence: &str) -> Option<Spoken> {
        let at = self.store.held_file(clip_name(voice, sentence))?;
        files::read(&at).ok().and_then(opus::decode)
    }

    /// Keeps `spoken`, `sentence` by `voice`, on disk alone.
    pub fn insert_as(&mut self, voice: &str, sentence: &str, spoken: &Spoken) {
        self.store
            .write(clip_name(voice, sentence), spoken.encoded());
    }

    /// Forgets what a sentence sounds like, here and on disk.
    ///
    /// Generation is sampled, so a sentence occasionally comes back silent
    /// or garbled, and a cache that keeps the first reading forever would
    /// keep that one. Forgetting puts it back among the unspoken.
    pub fn forget(&mut self, sentence: &str) {
        if self.clips.remove(sentence).is_some() {
            self.order.retain(|kept| kept != sentence);
        }
        self.packed.remove(sentence);
        let name = self.fingerprint(sentence);
        self.store.remove(name);
    }

    /// Forgets every clip, including other voices' and other texts'.
    ///
    /// A file is named by a hash of the sentence, so nothing can say which
    /// voice or which text one answers for without the sentence itself:
    /// clearing the cache is clearing the directory. Files it did not name
    /// are left where they are.
    pub fn forget_all(&mut self) {
        self.let_go();
        self.store.clear();
    }

    /// Lets go of every clip memory holds.
    fn let_go(&mut self) {
        self.clips.clear();
        self.order.clear();
        self.packed.clear();
    }

    /// Holds a clip in memory, letting the oldest go once there are enough:
    /// packed where it never reached the disk, memory then being the only
    /// record of it.
    fn keep(&mut self, sentence: String, kept: Spoken) {
        if self.clips.insert(sentence.clone(), kept).is_none() {
            self.order.push_back(sentence);
        }
        if self.order.len() <= IN_MEMORY {
            return;
        }
        let Some(oldest) = self.order.pop_front() else {
            return;
        };
        if let Some(clip) = self.clips.remove(&oldest)
            && !self.store.holds(self.fingerprint(&oldest))
        {
            let lasting = clip.lasting();
            self.packed.insert(oldest, (clip.into_encoded(), lasting));
        }
    }

    /// Where `sentence` is kept on disk, if anywhere.
    fn file_for(&self, sentence: &str) -> Option<PathBuf> {
        self.store.file(self.fingerprint(sentence))
    }

    /// Names a clip: the words, and everything besides them that decides
    /// how they sound.
    fn fingerprint(&self, sentence: &str) -> u64 {
        clip_name(&self.voice, sentence)
    }
}

#[cfg(test)]
pub(super) mod tests;

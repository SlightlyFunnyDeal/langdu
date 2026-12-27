//! Putting a clip into the cache from somewhere that is not the voice.
//!
//! The mirror of [`locating`](super::locating): that half names a clip for
//! something about to write it out, this one takes one a book carried and
//! makes it the cache's answer for its sentence. Both keep the same rule -
//! nothing outside the cache reaches a clip's file.
//!
//! Two steps for the same reason: [`ClipCache::depositor`] runs where the
//! reader is and opens nothing, and [`Depositor::deposit`] runs on the
//! thread doing the reading. What a deposit answers with is what landed,
//! which is what the reader adds to what it knows is held - so a clip
//! becomes playable where the cache lives rather than on the thread.
//!
//! A book's English goes in the same way, through [`TranslationDepositor`].

use std::time::Duration;

use crate::client::cache::disk::Deposits;
use crate::client::cache::{ClipCache, TranslationCache, clip_name, opus};
use crate::common::naming::translation_name;

/// What a thread needs to put clips into the cache: where they go, and
/// what the cache already holds.
#[derive(Debug)]
pub struct Depositor {
    deposits: Deposits,
    voice: String,
}

/// A clip that has landed, for [`ClipCache::deposited`].
#[derive(Debug)]
pub struct Deposited {
    name: u64,
    /// Its sentence, the clip and how long that sounds, where no file has it.
    held: Option<(String, Vec<u8>, Duration)>,
}

impl Depositor {
    /// Whether a clip for `sentence` is worth reading at all.
    ///
    /// Asked before a book's clip is fetched, so that opening a book whose
    /// audio this session already holds costs its text rather than its
    /// gigabytes.
    #[must_use]
    pub fn wants(&self, sentence: &str) -> bool {
        self.deposits.wants(clip_name(&self.voice, sentence))
    }

    /// Keeps `audio` as what `sentence` sounds like, answering what landed:
    /// the clip itself where it could not be written, for memory to hold.
    ///
    /// `None` where nothing landed: a sentence already spoken for is left
    /// alone, since a reading this session made is no worse than the one a
    /// book carried; and audio this cache could not read back is refused
    /// rather than kept, since a clip claimed and unplayable would stop
    /// the sentence being spoken at all. What is written is the bytes as
    /// they arrived, so a clip is the file its book carried rather than
    /// one re-encoded on the way in.
    pub fn deposit(&mut self, sentence: String, audio: Vec<u8>) -> Option<Deposited> {
        if !opus::is_clip(&audio) {
            return None;
        }
        let lasting = opus::duration_of(&audio, &audio)?;
        let name = clip_name(&self.voice, &sentence);
        let is_written = self.deposits.deposit(name, &audio)?;
        let held = (!is_written).then_some((sentence, audio, lasting));
        Some(Deposited { name, held })
    }
}

impl ClipCache {
    /// What a thread fills this cache through. What only memory holds is
    /// passed over as well: no file answers for it, and the session does.
    #[must_use]
    pub fn depositor(&self) -> Depositor {
        let in_hand = self.clips.keys().chain(self.packed.keys());
        let in_hand = in_hand.map(|sentence| self.fingerprint(sentence));
        Depositor {
            deposits: self.store.deposits(in_hand),
            voice: self.voice.clone(),
        }
    }

    /// Takes the word of a thread that a clip has landed: a file this cache
    /// would have written is there, or the clip itself is, which is what
    /// makes the sentence one it holds. One held for a voice since changed
    /// is let go.
    pub fn deposited(&mut self, landed: Deposited) {
        let Some((sentence, audio, lasting)) = landed.held else {
            self.store.claim(landed.name);
            return;
        };
        if self.fingerprint(&sentence) == landed.name {
            self.packed.insert(sentence, (audio, lasting));
        }
    }
}

/// What a thread needs to put translations into the cache: where they go
/// if anywhere, and what is already answered for.
///
/// The mirror of a clip's [`Depositor`].
#[derive(Debug)]
pub struct TranslationDepositor {
    deposits: Deposits,
    translator: String,
}

impl TranslationDepositor {
    /// Whether a sentence's English is worth taking at all.
    #[must_use]
    pub fn wants(&self, sentence: &str) -> bool {
        self.deposits.wants(self.fingerprint(sentence))
    }

    /// Keeps `english` as what `sentence` says, answering whether it was
    /// written down as well as taken.
    ///
    /// `None` where nothing landed, which is a sentence already answered
    /// for: what this session says stands, and rewriting a book's worth
    /// of them would be a book of copying to change nothing.
    pub fn deposit(&mut self, sentence: &str, english: &str) -> Option<bool> {
        self.deposits
            .deposit(self.fingerprint(sentence), english.as_bytes())
    }

    fn fingerprint(&self, sentence: &str) -> u64 {
        translation_name(&self.translator, sentence)
    }
}

impl TranslationCache {
    /// What a thread fills this cache through.
    ///
    /// What only memory holds is passed over, as a clip's is.
    #[must_use]
    pub fn depositor(&self) -> TranslationDepositor {
        let in_hand = self.held.keys().map(|sentence| self.fingerprint(sentence));
        TranslationDepositor {
            deposits: self.store.deposits(in_hand),
            translator: self.keyed_by().to_owned(),
        }
    }

    /// Takes the word of a thread that a sentence's English has landed.
    ///
    /// `stored` is that thread's word that a file this cache would have
    /// written is there, which is what makes the sentence one a later
    /// session holds too.
    pub fn deposited(&mut self, sentence: String, english: String, stored: bool) {
        if stored {
            let name = self.fingerprint(&sentence);
            self.store.claim(name);
        }
        self.held.insert(sentence, english);
    }
}

#[cfg(test)]
mod tests {
    use crate::client::cache::ClipCache;
    use crate::client::fixtures::{
        FIXTURE_SAMPLES, fixture_clip as clip, fixture_spoken, temp_dir,
    };

    /// The whole point: a clip that arrived with a book is what the cache
    /// answers with afterwards, so the sentence is never spoken again.
    #[test]
    fn a_deposited_clip_is_what_the_cache_answers_with() {
        let dir = temp_dir("deposit");
        let mut cache = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
        let mut depositor = cache.depositor();

        let landed = depositor
            .deposit("你好".to_owned(), clip(2048))
            .expect("it lands");
        cache.deposited(landed);

        assert!(cache.holds("你好"));
        let clip = cache.get("你好").expect("it reads back");
        assert_eq!(clip.sample_rate, 24_000);
        assert_eq!(clip.samples.len(), FIXTURE_SAMPLES);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A later session finds it too, which is what depositing is for: a
    /// book is imported once rather than on every open.
    #[test]
    fn a_deposited_clip_outlives_the_session() {
        let dir = temp_dir("deposit-later");
        let mut depositor = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned()).depositor();
        depositor.deposit("你好".to_owned(), clip(1024));

        let later = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());

        assert!(later.holds("你好"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A clip is keyed by the voice reading it, so a book imported under
    /// one voice does not answer for another.
    #[test]
    fn a_deposit_answers_only_for_the_voice_that_took_it() {
        let dir = temp_dir("deposit-voice");
        let mut depositor = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned()).depositor();
        depositor.deposit("你好".to_owned(), clip(1024));

        let ryan = ClipCache::on_disk(Some(dir.clone()), "ryan".to_owned());

        assert!(!ryan.holds("你好"), "one voice answered for another");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What this session already said stands: a book's reading of a
    /// sentence is no better than the one already held, and rewriting
    /// every one of them would be a book of copying to change nothing.
    #[test]
    fn a_sentence_already_spoken_for_is_left_alone() {
        let dir = temp_dir("deposit-held");
        let mut cache = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
        cache.insert("你好".to_owned(), fixture_spoken(&[0.5]));
        let mut depositor = cache.depositor();

        assert!(depositor.deposit("你好".to_owned(), clip(-2048)).is_none());

        let clip = cache.get("你好").expect("the first reading stands");
        assert!((clip.samples[0] - 0.5).abs() < 1e-4, "{:?}", clip.samples);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A book may carry audio of any shape, and one this cache cannot read
    /// back would be a sentence claimed and silent - the worst answer,
    /// since nothing would play and nothing would be asked for either.
    #[test]
    fn audio_this_cache_cannot_read_back_is_refused() {
        let dir = temp_dir("deposit-foreign");
        let cache = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
        let mut depositor = cache.depositor();

        assert!(
            depositor
                .deposit("你好".to_owned(), b"not audio at all".to_vec())
                .is_none()
        );
        assert!(
            depositor.deposit("再見".to_owned(), stereo()).is_none(),
            "stereo"
        );

        assert!(!cache.holds("你好"), "junk was claimed as a clip");
        assert!(!cache.holds("再見"), "another shape was claimed as a clip");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Audio of a kind this cache cannot read back, which is what a book
    /// carrying someone else's narration would arrive as.
    fn stereo() -> Vec<u8> {
        let mut into = std::io::Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 24_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(&mut into, spec).expect("a writer");
        writer.write_sample(0_i16).expect("a sample");
        writer.write_sample(0_i16).expect("a sample");
        writer.finalize().expect("the clip");
        into.into_inner()
    }

    /// The other half of the deposit: a sentence already spoken for is
    /// passed over before its clip is ever read.
    #[test]
    fn what_is_held_is_not_wanted() {
        let dir = temp_dir("deposit-wants");
        let mut cache = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
        cache.insert("你好".to_owned(), fixture_spoken(&[0.5]));
        let depositor = cache.depositor();

        assert!(!depositor.wants("你好"), "it asked for what it holds");
        assert!(depositor.wants("再見"), "it passed over what it lacks");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A session that writes nothing down holds a book's audio itself, for
    /// the voice it was taken for, and wants none of it twice.
    #[test]
    fn a_cache_with_nowhere_to_write_holds_what_landed() {
        let mut cache = ClipCache::on_disk(None, "vivian".to_owned());
        let mut depositor = cache.depositor();
        let landed = depositor.deposit("你好".to_owned(), clip(2048));
        let late = depositor.deposit("再見".to_owned(), clip(2048));

        cache.deposited(landed.expect("it lands"));

        assert!(
            !cache.depositor().wants("你好"),
            "it asked for what it holds"
        );
        assert!(cache.locate("你好").is_some(), "it cannot be saved again");
        let clip = cache.get("你好").expect("it plays");
        assert_eq!(clip.samples.len(), FIXTURE_SAMPLES);
        cache.voice_as("ryan".to_owned());
        cache.deposited(late.expect("it lands"));
        assert!(!cache.holds("再見"), "one voice answered for another");
    }
}

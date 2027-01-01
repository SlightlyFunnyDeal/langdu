//! What has already been translated.
//!
//! Keyed by the sentence, for the reason a clip is: a span means nothing
//! against a text it does not index, where the sentence answers for itself.
//! Beside the clips rather than among them - the same directory, its own
//! extension - so a session keeps one place or none.
//!
//! What a clip's cache reaches the disk for on one call, this does on two:
//! [`TranslationCache::english`] answers out of memory and
//! [`TranslationCache::read_in`] is the half that opens a file. The pane
//! showing a translation is drawn from what is in hand rather than from
//! what is stored, so drawing it never needs the cache mutably.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::common::naming::translation_name;

use crate::client::cache::disk::{Store, TRANSLATION};
use crate::client::files::read_text;

/// The sentences translated so far, in memory and on disk.
///
/// Everything read stays in memory: a novel's English is megabytes where
/// its audio is gigabytes, so there is nothing here to bound.
#[derive(Debug)]
pub struct TranslationCache {
    pub(super) held: HashMap<String, String>,
    pub(super) store: Store,
    /// What besides the words decides the English: the checkpoint that
    /// answered, so that changing it is a different translation rather
    /// than a wrong one.
    translator: String,
}

impl Default for TranslationCache {
    /// A cache of no translator's, in memory alone.
    fn default() -> Self {
        Self::on_disk(None, String::new())
    }
}

impl TranslationCache {
    /// A cache that keeps translations under `dir` between sessions.
    #[must_use]
    pub fn on_disk(dir: Option<PathBuf>, translator: String) -> Self {
        Self {
            held: HashMap::new(),
            store: Store::open(dir, TRANSLATION),
            translator,
        }
    }

    /// What answered, which is what a saved book records as having made
    /// its English - kept here because it is what the cache is keyed by,
    /// so nothing else has to carry a second copy of it.
    #[must_use]
    pub fn keyed_by(&self) -> &str {
        &self.translator
    }

    /// Whether `sentence` has been translated already, here or in a session
    /// before this one.
    #[must_use]
    pub fn holds(&self, sentence: &str) -> bool {
        self.held.contains_key(sentence) || self.store.holds(self.fingerprint(sentence))
    }

    /// Whether another langdu has translated `sentence` since the directory
    /// was read. Asks the filesystem, so not for every frame.
    pub(in crate::client) fn has_missed(&self, sentence: &str) -> bool {
        self.store.has_missed(self.fingerprint(sentence))
    }

    /// Reads the directory again, for what another langdu has translated and
    /// cleared since.
    pub fn catch_up(&mut self) {
        self.store.catch_up();
    }

    /// The English of `sentence`, if it is in hand.
    ///
    /// Memory alone, so that whatever draws this touches no file and takes
    /// nothing mutably. A sentence this answers `None` for may still be
    /// one [`Self::holds`], which is what [`Self::read_in`] is for.
    pub fn english(&self, sentence: &str) -> Option<&str> {
        self.held.get(sentence).map(String::as_str)
    }

    /// Brings a stored translation into memory, where there is one to
    /// bring.
    ///
    /// A file that cannot be read is forgotten rather than reported, the
    /// rule a clip is read back under: claiming a sentence while refusing
    /// to give it back would leave it neither shown nor asked for.
    pub fn read_in(&mut self, sentence: &str) {
        let Some(at) = self.file_for(sentence) else {
            return;
        };
        match read_text(&at) {
            Ok(english) => {
                self.held.insert(sentence.to_owned(), english);
            }
            Err(_) => self.forget(sentence),
        }
    }

    /// Keeps what a translator just answered, in memory and on disk.
    pub fn insert(&mut self, sentence: String, english: String) {
        let name = self.fingerprint(&sentence);
        self.store.write(name, english.as_bytes());
        self.held.insert(sentence, english);
    }

    /// Forgets what a sentence says in English, here and on disk.
    pub fn forget(&mut self, sentence: &str) {
        self.held.remove(sentence);
        let name = self.fingerprint(sentence);
        self.store.remove(name);
    }

    /// Forgets every translation, including other translators' and other
    /// texts'.
    ///
    /// A file is named by a hash of the sentence, so nothing can say which
    /// checkpoint or which text one answers for without the sentence
    /// itself. Files it did not name are left where they are.
    pub fn forget_all(&mut self) {
        self.held.clear();
        self.store.clear();
    }

    /// Where `sentence` is kept on disk, if anywhere.
    fn file_for(&self, sentence: &str) -> Option<PathBuf> {
        self.store.file(self.fingerprint(sentence))
    }

    pub(super) fn fingerprint(&self, sentence: &str) -> u64 {
        translation_name(&self.translator, sentence)
    }
}

#[cfg(test)]
mod tests {
    use super::TranslationCache;
    use crate::client::fixtures::temp_dir;

    const SENTENCE: &str = "今天天氣很好。";
    const ENGLISH: &str = "The weather is fine today.";

    /// One sentence written by an earlier cache, and the later cache that
    /// finds it: what reopening a text sees.
    fn reopened(name: &str) -> (std::path::PathBuf, TranslationCache) {
        let dir = temp_dir(name);
        let mut earlier = TranslationCache::on_disk(Some(dir.clone()), "qwen3-0.6b".to_owned());
        earlier.insert(SENTENCE.to_owned(), ENGLISH.to_owned());
        (
            dir.clone(),
            TranslationCache::on_disk(Some(dir), "qwen3-0.6b".to_owned()),
        )
    }

    /// The reason the disk half exists: a later session finds what an
    /// earlier one answered, without a model behind it at all.
    #[test]
    fn a_later_session_finds_what_an_earlier_one_answered() {
        let (dir, mut later) = reopened("translation-later");

        assert!(later.holds(SENTENCE), "it did not outlive the session");
        assert_eq!(later.english(SENTENCE), None, "it was read before it was");
        later.read_in(SENTENCE);

        assert_eq!(later.english(SENTENCE), Some(ENGLISH));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A larger checkpoint reads the same sentence differently, so it is a
    /// different answer rather than the same one.
    #[test]
    fn another_translator_does_not_answer_for_the_same_words() {
        let (dir, _) = reopened("translation-other");

        let larger = TranslationCache::on_disk(Some(dir.clone()), "qwen3-1.7b".to_owned());

        assert!(
            !larger.holds(SENTENCE),
            "one checkpoint answered for another"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Claiming a sentence while refusing to give it back would leave it
    /// neither shown nor asked for.
    #[test]
    fn a_file_that_is_not_utf8_leaves_the_sentence_untranslated() {
        let (dir, mut later) = reopened("translation-broken");
        let at = later.file_for(SENTENCE).expect("it is kept on disk");
        std::fs::write(&at, [0xff, 0xfe]).expect("the file is writable");

        later.read_in(SENTENCE);

        assert_eq!(later.english(SENTENCE), None, "junk was read as English");
        assert!(!later.holds(SENTENCE), "it is held but cannot be read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_forgotten_sentence_stays_forgotten_in_a_later_session() {
        let (dir, mut later) = reopened("translation-forgotten");

        later.forget(SENTENCE);

        assert!(!later.holds(SENTENCE), "it was forgotten in name only");
        let after = TranslationCache::on_disk(Some(dir.clone()), "qwen3-0.6b".to_owned());
        assert!(!after.holds(SENTENCE), "the file outlived the forgetting");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A text cleared here is cleared of what another langdu made of it since.
    #[test]
    fn a_forgotten_sentence_takes_another_session_s_english_with_it() {
        let (dir, mut ours) = reopened("translation-forgotten-theirs");
        let mut theirs = TranslationCache::on_disk(Some(dir.clone()), "qwen3-0.6b".to_owned());
        theirs.insert("再見。".to_owned(), "Goodbye.".to_owned());

        ours.forget("再見。");

        let after = TranslationCache::on_disk(Some(dir.clone()), "qwen3-0.6b".to_owned());
        assert!(
            !after.holds("再見。"),
            "the other session's English was left"
        );
        assert!(after.holds(SENTENCE), "it took another sentence's too");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file is named by a hash, so nothing can say which translator it
    /// answers for: clearing the cache clears the directory.
    #[test]
    fn forgetting_everything_takes_another_translator_with_it() {
        let (dir, mut cache) = reopened("translation-forget-all");
        let mut larger = TranslationCache::on_disk(Some(dir.clone()), "qwen3-1.7b".to_owned());
        larger.insert(SENTENCE.to_owned(), "Fine weather today.".to_owned());

        cache.forget_all();

        assert!(!cache.holds(SENTENCE));
        let after = TranslationCache::on_disk(Some(dir.clone()), "qwen3-1.7b".to_owned());
        assert!(!after.holds(SENTENCE), "another answer was left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The two kinds share a directory, so each must leave the other's
    /// files alone.
    #[test]
    fn forgetting_every_translation_leaves_the_clips_alone() {
        let (dir, mut cache) = reopened("translation-forget-clips");
        let clip = dir.join("0123456789abcdef.opus");
        std::fs::write(&clip, b"a clip").expect("the directory is writable");

        cache.forget_all();

        assert!(clip.exists(), "a clip was taken by a translation clear");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_a_directory_nothing_is_written() {
        let mut cache = TranslationCache::default();

        cache.insert(SENTENCE.to_owned(), ENGLISH.to_owned());

        assert_eq!(cache.english(SENTENCE), Some(ENGLISH), "the session forgot");
        assert!(cache.file_for(SENTENCE).is_none(), "it named a file anyway");
    }

    #[test]
    fn a_sentence_nobody_translated_is_not_held() {
        let cache = TranslationCache::default();

        assert!(!cache.holds(SENTENCE));
        assert_eq!(cache.english(SENTENCE), None);
    }
}

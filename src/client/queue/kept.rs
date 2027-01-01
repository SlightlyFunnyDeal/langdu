//! What a sentence has already been given, whichever kind a job wants.
//!
//! A job counts its progress against one cache, and which one is what its
//! kind says.

use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::queue::job::JobKind;
use crate::common::batch::Batch;

/// Both caches, borrowed for as long as a job is asked about them.
#[derive(Debug, Clone, Copy)]
pub struct Kept<'a> {
    /// What has been spoken.
    pub clips: &'a ClipCache,
    /// What has been translated.
    pub translations: &'a TranslationCache,
}

impl Kept<'_> {
    /// Whether `sentence` has already been given what `kind` would give it.
    #[must_use]
    pub fn holds(&self, kind: JobKind, sentence: &str) -> bool {
        match kind {
            JobKind::Speak => self.clips.holds(sentence),
            JobKind::Translate => self.translations.holds(sentence),
        }
    }

    /// Whether another langdu has answered for some of `batch` since the
    /// caches read their directory. Asks the filesystem of every sentence, so
    /// this is for a batch about to be asked for.
    ///
    /// Never so of one asked for anew: the file there is what it replaces.
    #[must_use]
    pub fn is_behind(&self, batch: &Batch) -> bool {
        match batch {
            Batch::Speak(asked) => asked.iter().any(|one| self.clips.has_missed(one)),
            Batch::Translate(asked) => asked.iter().any(|one| self.translations.has_missed(one)),
            Batch::Retranslate(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Kept;
    use crate::client::cache::{ClipCache, TranslationCache};
    use crate::client::fixtures::temp_dir;
    use crate::common::batch::Batch;

    #[test]
    fn english_another_langdu_wrote_is_taken_up_but_not_when_asked_for_anew() {
        let dir = temp_dir("kept-behind");
        let clips = ClipCache::default();
        let opened = || TranslationCache::on_disk(Some(dir.clone()), "translator".to_owned());
        let (mut ours, mut theirs) = (opened(), opened());
        let asked = vec!["你好。".to_owned()];
        let is_behind = |translations: &TranslationCache, batch: &Batch| {
            let clips = &clips;
            Kept {
                clips,
                translations,
            }
            .is_behind(batch)
        };
        assert!(!is_behind(&ours, &Batch::Translate(asked.clone())));

        theirs.insert("你好。".to_owned(), "Hello.".to_owned());

        assert!(is_behind(&ours, &Batch::Translate(asked.clone())));
        assert!(!is_behind(&ours, &Batch::Retranslate(asked.clone())));
        ours.catch_up();
        assert!(ours.holds("你好。"), "it was not taken up");
        assert!(!is_behind(&ours, &Batch::Translate(asked)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

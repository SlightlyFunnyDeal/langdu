//! What a sentence has already been given, whichever kind a job wants.
//!
//! A job counts its progress against one cache, and which one is what its
//! kind says.

use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::queue::job::JobKind;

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
}

//! What has already been spoken and translated, as the app holds it: the
//! client's two caches, each a resource of its own.

use bevy_derive::{Deref, DerefMut};
use bevy_ecs::prelude::{ResMut, Resource};
use bevy_ecs::system::SystemParam;

pub use crate::client::cache::{Deposited, Depositor, TranslationDepositor};

/// The sentences spoken so far, in memory and on disk.
#[derive(Debug, Default, Resource, Deref, DerefMut)]
pub struct ClipCache(pub crate::client::cache::ClipCache);

/// Every sentence's English, in memory and on disk.
#[derive(Debug, Default, Resource, Deref, DerefMut)]
pub struct TranslationCache(pub crate::client::cache::TranslationCache);

/// Both caches, for a clear, which takes what a sentence has been given
/// without caring which kind it is.
///
/// Mutable throughout, since emptying is the only thing asked of it here;
/// what counts a job's progress against the two reads them instead.
#[derive(SystemParam)]
pub struct Caches<'w> {
    clips: ResMut<'w, ClipCache>,
    translations: ResMut<'w, TranslationCache>,
}

impl Caches<'_> {
    /// Forgets everything one sentence has been given.
    pub fn forget(&mut self, sentence: &str) {
        self.clips.forget(sentence);
        self.translations.forget(sentence);
    }

    /// Forgets everything either cache holds, whatever text or voice it
    /// answers for.
    pub fn forget_all(&mut self) {
        self.clips.forget_all();
        self.translations.forget_all();
    }

    /// Takes an importing thread's word that a clip has landed.
    pub fn deposited_clip(&mut self, landed: Deposited) {
        self.clips.deposited(landed);
    }

    /// The same for a sentence's English, `stored` being that thread's
    /// word that it was written down as well as taken.
    pub fn deposited_english(&mut self, sentence: String, english: String, stored: bool) {
        self.translations.deposited(sentence, english, stored);
    }
}

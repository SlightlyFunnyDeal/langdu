//! What a sentence has already been given, whichever kind a job wants.
//!
//! A job counts its progress against one cache, and which one is what its
//! kind says; what only asks reaches both through here so that no caller has
//! to hold the pair itself. Read-only throughout: the borrow is what marks a
//! resource changed, and this is asked on every frame a job is worked. What
//! may also have to catch up with the disk takes
//! [`Caches`](crate::ui::voice::cache::Caches).

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::Res;
use bevy_ecs::system::SystemParam;

use crate::ui::queue::jobs::JobKind;
use crate::ui::voice::cache::{ClipCache, TranslationCache};

/// Both caches, asked by kind.
#[derive(SystemParam)]
pub struct Kept<'w> {
    clips: Res<'w, ClipCache>,
    translations: Res<'w, TranslationCache>,
}

impl Kept<'_> {
    /// Both caches as the client's queue asks them.
    pub fn kept(&self) -> crate::client::queue::kept::Kept<'_> {
        crate::client::queue::kept::Kept {
            clips: &self.clips,
            translations: &self.translations,
        }
    }

    /// Whether either moved this frame, which is what a row counting its
    /// progress is rebuilt by.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        JobKind::ALL.into_iter().any(|kind| self.has_changed(kind))
    }

    /// Whether the one holding `kind` moved this frame.
    #[must_use]
    pub fn has_changed(&self, kind: JobKind) -> bool {
        match kind {
            JobKind::Speak => self.clips.is_changed(),
            JobKind::Translate => self.translations.is_changed(),
        }
    }
}

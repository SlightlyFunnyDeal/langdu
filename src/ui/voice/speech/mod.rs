//! The models off the frame loop, as the app holds them: the client's
//! voice thread as a resource, and the system that keeps what it says.

#[cfg(test)]
mod tests;

use bevy_derive::{Deref, DerefMut};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{ResMut, Resource};

pub use crate::client::voice::{Checkpoints, TranslatorState, VoiceState};

use crate::ui::voice::cache::{ClipCache, TranslationCache};

/// The synthesis thread, and what it last said about itself.
#[derive(Resource, Deref, DerefMut)]
pub struct Speech(pub crate::client::voice::Speech);

/// Takes what the thread has finished and keeps it.
pub fn collect_speech(
    mut speech: ResMut<Speech>,
    mut clips: ResMut<ClipCache>,
    mut translations: ResMut<TranslationCache>,
) {
    let taken = speech.take_replies();
    if taken.is_empty() {
        return;
    }
    // Each cache is marked only if it was given something, since each is
    // what a different part of the screen is rebuilt from.
    let stored = speech.keep(
        taken,
        clips.bypass_change_detection(),
        translations.bypass_change_detection(),
    );
    if stored.clips {
        clips.set_changed();
    }
    if stored.translations {
        translations.set_changed();
    }
}

/// The far ends of a test voice's channels, as the app's tests reach them.
#[cfg(test)]
#[derive(Resource, Deref)]
pub struct SpeechDouble(pub crate::client::voice::SpeechDouble);

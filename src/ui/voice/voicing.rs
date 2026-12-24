//! Which voice a session reads with, changed while it runs: another of the
//! loaded model's speakers is the next request asked in their voice,
//! another model is its thread put down and the next one's started, and so
//! is any speaker picked once the voice has failed.

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use crate::client::fetch::Fetchable;
use crate::client::session::{self, VoiceSettings};
use crate::client::settings::Setting;
use crate::client::voice::{
    Checkpoints, HeldThread, Speech as ClientSpeech, SynthesisThread, VoiceKind, VoiceState,
};
use crate::reader::Reader;
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use rust_i18n::t;

use crate::ui::book::export::Exports;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::{JobKind, Jobs};
use crate::ui::reading::welcome::{Equipment, Piece};
use crate::ui::settings::Preferences;
use crate::ui::voice::cache::ClipCache;
use crate::ui::voice::speech::Speech;
use crate::ui::voice::transport::Voice;

/// What the voice thread was started from, and what another is started
/// from: the settings it reads by, the dictionary it reads through, the
/// thread itself, and whether the second graphics card was left asleep.
#[derive(Resource)]
pub struct Voicing {
    held: HeldThread,
    settings: VoiceSettings,
    reader: Arc<Reader>,
    card_asleep: bool,
}

impl Voicing {
    /// The thread `held`, started from `settings`, in a session that left
    /// the second graphics card asleep where `client::card` says so.
    #[must_use]
    pub fn new(held: HeldThread, settings: VoiceSettings, reader: Arc<Reader>) -> Self {
        Self {
            held,
            settings,
            reader,
            card_asleep: crate::client::card::left_asleep(),
        }
    }

    /// Reads through `reader` from now on, as the dictionaries changed.
    pub fn reread(&mut self, reader: Arc<Reader>) {
        self.reader = reader;
    }

    /// The reader a voice switched to reads through.
    #[cfg(test)]
    pub(crate) fn reader(&self) -> &Reader {
        &self.reader
    }

    /// The voice reading now.
    #[must_use]
    pub const fn voice(&self) -> VoiceKind {
        self.settings.voice
    }

    /// Where `voice` is read from: the files named for the voice in use,
    /// and another voice's own default.
    #[must_use]
    pub fn models_of(&self, voice: VoiceKind) -> PathBuf {
        models_for(&self.settings, voice).unwrap_or_else(|| voice.fetched_models())
    }

    /// What fetches `voice` to where it is read from; none where the
    /// settings name a folder no fetch lands in.
    #[must_use]
    pub fn fetches(&self, voice: VoiceKind) -> Option<Fetchable> {
        voice.fetched_into(&self.models_of(voice))
    }

    /// The same, every voice started from here on the CPU, so that a test
    /// opens no graphics device.
    #[cfg(test)]
    pub const fn on_the_cpu(&mut self) {
        self.settings.cpu = true;
    }

    /// The same, `voice` reading, as its default speaker.
    #[cfg(test)]
    pub fn reading_as(&mut self, voice: VoiceKind) {
        self.settings = picked(&self.settings, voice, voice.default_speaker());
    }

    /// The same, its voice read from `models`, which a test fills.
    #[cfg(test)]
    pub fn fetched_at(&mut self, models: PathBuf) {
        self.settings.models = Some(models);
    }

    /// What `speaker` of `voice` would read from, were they picked.
    fn checkpoints_for(&self, voice: VoiceKind, speaker: &str) -> Option<Checkpoints> {
        checkpoints_of(&picked(&self.settings, voice, speaker)).ok()
    }

    /// What `speaker` of `voice`'s clips are kept under, a sample's among
    /// them.
    #[must_use]
    pub fn key_of(&self, voice: VoiceKind, speaker: &str) -> Option<String> {
        let checkpoints = self.checkpoints_for(voice, speaker)?;
        let narrator = session::narrator(&checkpoints);
        Some(session::voice_key(voice, &narrator))
    }

    /// A thread speaking as `voice` on the CPU beside the one reading, with
    /// no translator, for a voice that reads one sentence at a time.
    #[must_use]
    pub fn spawn_beside(&self, voice: VoiceKind) -> Option<(ClientSpeech, SynthesisThread)> {
        let checkpoints = Checkpoints {
            translator: None,
            ..self.checkpoints_for(voice, voice.default_speaker())?
        };
        let reader = Arc::clone(&self.reader);
        Some(ClientSpeech::spawn(checkpoints, reader, true, None))
    }

    /// Who reads, as the settings spell them, or the voice's own default.
    #[must_use]
    pub fn speaker(&self) -> &str {
        let settings = &self.settings;
        settings
            .voice
            .speaker_or_default(settings.speaker.as_deref())
    }
}

/// A speaker picked to read from now on.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SwitchVoice {
    /// The model they are a speaker of.
    pub voice: VoiceKind,
    /// Who they are, as the settings spell them.
    pub speaker: String,
}

/// Everything a switch reaches: the thread, the sentence sounding, what was
/// kept under the last voice's name, what an export records and the welcome
/// page shows, the queue that asks again in the new voice, and the file.
#[derive(SystemParam)]
pub struct Switching<'w> {
    voicing: ResMut<'w, Voicing>,
    speech: ResMut<'w, Speech>,
    voice: Voice<'w>,
    preferences: ResMut<'w, Preferences>,
    clips: ResMut<'w, ClipCache>,
    exports: ResMut<'w, Exports>,
    equipment: ResMut<'w, Equipment>,
    jobs: ResMut<'w, Jobs>,
    opened: Res<'w, Opened>,
    toasts: ResMut<'w, Toasts>,
}

/// Reads with the last speaker picked this frame.
pub fn switch_voice(mut picked: MessageReader<SwitchVoice>, mut switching: Switching) {
    if let Some(pick) = picked.read().last() {
        switching.switch(pick);
    }
}

impl Switching<'_> {
    fn switch(&mut self, pick: &SwitchVoice) {
        let has_failed = matches!(self.speech.state(), VoiceState::Failed(_));
        let is_reading =
            pick.voice == self.voicing.voice() && pick.speaker == self.voicing.speaker();
        if is_reading && !has_failed {
            // Qwen3 kept for the next start, taken back.
            if self.voicing.card_asleep && self.preferences.voice_in_file() != pick.voice {
                self.keep(pick);
            }
            return;
        }
        // Qwen3 wants the card left asleep, which only a start can wake.
        let is_carded = pick.voice == VoiceKind::Qwen3 && !self.preferences.settings().cpu;
        if self.voicing.card_asleep && is_carded {
            self.keep(pick);
            self.toasts.say(t!("voice.next-start"));
            return;
        }
        let last = self.voicing.settings.clone();
        // Nothing the pass in flight says is in the new voice, and nothing
        // it failed to say is the new voice's failing.
        self.speech.abandon_pass();
        self.jobs.interrupt();
        let settings = picked(&last, pick.voice, &pick.speaker);
        let Ok(checkpoints) = checkpoints_of(&settings) else {
            return;
        };
        if pick.voice == last.voice && !has_failed {
            self.speech.read_as(checkpoints.speaker.clone());
        } else if let Err(why) = self.respawn(&settings, checkpoints.clone()) {
            self.toasts.warn(why);
            if let Ok(restored) = checkpoints_of(&last) {
                let _ = self.respawn(&last, restored);
            }
            return;
        }
        self.voiced(&checkpoints);
        // One starting again as it was is not a pick to keep.
        if !is_reading {
            self.keep(pick);
        }
        self.voicing.settings = settings;
    }

    /// Writes the pick to the file: the voice, where the file or the
    /// session names another, which forgets the last one's speaker and
    /// files, then the speaker.
    fn keep(&mut self, pick: &SwitchVoice) {
        let speaker = Setting::Speaker(pick.speaker.clone());
        let is_voiced =
            pick.voice == self.voicing.voice() && pick.voice == self.preferences.voice_in_file();
        let written = if is_voiced {
            self.preferences.change(&speaker)
        } else {
            self.preferences
                .change(&Setting::Voice(pick.voice))
                .and_then(|()| self.preferences.change(&speaker))
        };
        if let Err(why) = written {
            self.toasts.warn(why);
        }
    }

    /// Puts the thread down and starts one for `checkpoints`.
    fn respawn(
        &mut self,
        settings: &VoiceSettings,
        checkpoints: Checkpoints,
    ) -> Result<(), String> {
        let voicing = &self.voicing;
        let batch = settings
            .batch
            .filter(|_| !settings.voice.reads_one_at_a_time())
            .map(usize::from);
        let reader = Arc::clone(&voicing.reader);
        let respawned =
            ClientSpeech::respawn(&voicing.held, checkpoints, reader, settings.cpu, batch)?;
        self.speech.0 = respawned;
        Ok(())
    }

    /// What was kept under the last voice's name, put under the new one's,
    /// and the chapter being read made again in it.
    fn voiced(&mut self, checkpoints: &Checkpoints) {
        self.voice.restart();
        let narrator = session::narrator(checkpoints);
        self.clips
            .voice_as(session::voice_key(checkpoints.voice, &narrator));
        self.exports.narrator = narrator;
        self.equipment.voice = Piece::voice(checkpoints);
        self.jobs
            .revive_finished(Some(self.opened.index()), JobKind::Speak);
    }
}

/// The settings `last` becomes with `speaker` of `voice` reading.
fn picked(last: &VoiceSettings, voice: VoiceKind, speaker: &str) -> VoiceSettings {
    VoiceSettings {
        voice,
        speaker: Some(speaker.to_owned()),
        models: models_for(last, voice),
        ..last.clone()
    }
}

/// The files named for `voice` in `last`: the voice in use keeps those it
/// was given, and another reads from its own default.
fn models_for(last: &VoiceSettings, voice: VoiceKind) -> Option<PathBuf> {
    last.models.clone().filter(|_| voice == last.voice)
}

/// What a thread for `settings` reads from. A batch given at the start is
/// Qwen3's alone, so it is not refused beside a voice picked later.
fn checkpoints_of(settings: &VoiceSettings) -> Result<Checkpoints, String> {
    session::checkpoints(&VoiceSettings {
        batch: None,
        ..settings.clone()
    })
}

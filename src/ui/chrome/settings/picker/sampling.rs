//! A speaker's sample, played once the pick has rested on them a moment:
//! built in for Qwen3's speakers, and for the rest kept on disk under their
//! voice, asked of the voice reading where they are its speaker, and of a
//! thread beside it on the CPU where they are another's. Qwen3 is not loaded
//! beside the reading: a card holds one.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::client::cache::{Clip, ClipCache as Scratch, TranslationCache};
use crate::client::voice::{SAMPLE, Speech as ClientSpeech, SynthesisThread, VoiceKind};
use crate::common::clip::{Spoken, opus};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Query, Ref, Res, ResMut, Resource, With};
use bevy_ecs::system::SystemParam;

use super::{Picker, Supply, VoiceRow, VoicesRows};
use crate::ui::chrome::overlay::Pick;
use crate::ui::settings::Preferences;
use crate::ui::voice::cache::ClipCache;
use crate::ui::voice::playback::{Player, Playing};
use crate::ui::voice::speech::Speech;
use crate::ui::voice::voicing::Voicing;

/// How long the pick rests on a speaker before their sample plays: long
/// enough to pass over them on the way to another.
pub const HOLD: Duration = Duration::from_millis(300);

/// How far the held speaker's sample has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sample {
    /// Waiting for the pick to have rested on them for [`HOLD`].
    Resting,
    /// Refused by a busy thread, and asked for again each frame.
    Due,
    /// Asked for, and not yet heard.
    Asked,
    /// Played, or never to be.
    Done,
}

/// The speaker the pick rests on, their sample where one is built in, what
/// their clips are kept under, since when, and how far their sample has got.
#[derive(Debug)]
struct Held {
    voice: VoiceKind,
    speaker: &'static str,
    built_in: Option<&'static [u8]>,
    key: String,
    since: Instant,
    sample: Sample,
}

/// A voice other than the one reading, spoken on the CPU for its samples.
struct Beside {
    voice: VoiceKind,
    speech: ClientSpeech,
    thread: SynthesisThread,
}

/// What the picker's samples stand on: the speaker held, the threads
/// beside the reading's, every sample heard this session, and whether one
/// is in the sink.
#[derive(Default, Resource)]
pub struct Sampling {
    held: Option<Held>,
    beside: Vec<Beside>,
    kept: HashMap<String, Spoken>,
    is_in_sink: bool,
}

impl Sampling {
    /// Whether only time is wanted before a sample plays or is asked for,
    /// so that no thread will bring back the frame it is due in.
    pub fn is_waiting(&self) -> bool {
        (self.held.as_ref()).is_some_and(|held| held.sample == Sample::Resting)
    }

    /// Lets go of the speaker held and puts the threads beside down, off
    /// this thread: stopping one waits out a load or a pass. Answers
    /// whether a sample was left in the sink.
    pub fn put_down(&mut self) -> bool {
        self.held = None;
        let beside = std::mem::take(&mut self.beside);
        if !beside.is_empty() {
            let stopping = std::thread::Builder::new().name("sample-stop".to_owned());
            let _ = stopping.spawn(move || {
                for each in beside {
                    each.thread.stop();
                }
            });
        }
        std::mem::take(&mut self.is_in_sink)
    }

    /// The held speaker as though the pick had rested on them long enough.
    #[cfg(test)]
    pub fn rest(&mut self) {
        if let Some(held) = &mut self.held {
            held.since = Instant::now().checked_sub(HOLD).unwrap_or(held.since);
        }
    }

    /// Whether a sample is in the sink, which is what a test reads.
    #[cfg(test)]
    pub const fn is_in_sink(&self) -> bool {
        self.is_in_sink
    }
}

/// Holds the speaker the pick is on, anew whenever it moves to another.
pub fn follow_pick(
    lists: Query<Ref<Pick>, With<VoicesRows>>,
    (picker, voicing): (Res<Picker>, Res<Voicing>),
    mut sampling: ResMut<Sampling>,
) {
    let Ok(pick) = lists.single() else {
        return;
    };
    if !pick.is_changed() && !picker.is_changed() {
        return;
    }
    let who = match picker.rows.get(pick.at()) {
        Some(VoiceRow::Speaker {
            voice,
            speaker,
            supply,
            ..
        }) => {
            // One read from a folder named in the settings may be another
            // checkpoint, which speaks for itself.
            let built_in =
                (voice.built_in_sample(speaker.name)).filter(|_| voicing.fetches(*voice).is_some());
            let is_heard = *supply == Supply::Here || built_in.is_some();
            is_heard.then_some((*voice, speaker.name, built_in))
        }
        _ => None,
    };
    if sampling
        .held
        .as_ref()
        .map(|held| (held.voice, held.speaker))
        == who.map(|(voice, speaker, _)| (voice, speaker))
    {
        return;
    }
    sampling.held = who.and_then(|(voice, speaker, built_in)| {
        Some(Held {
            voice,
            speaker,
            built_in,
            key: voicing.key_of(voice, speaker)?,
            since: Instant::now(),
            sample: Sample::Resting,
        })
    });
}

/// What playing a sample reaches.
#[derive(SystemParam)]
pub struct Sampler<'w> {
    sampling: ResMut<'w, Sampling>,
    voicing: Res<'w, Voicing>,
    speech: ResMut<'w, Speech>,
    clips: ResMut<'w, ClipCache>,
    player: Res<'w, Player>,
    playing: ResMut<'w, Playing>,
    preferences: Res<'w, Preferences>,
}

/// Keeps every sample spoken, and plays the held speaker's once the pick
/// has rested on them.
pub fn sound_samples(mut sampler: Sampler) {
    sampler.keep_spoken();
    sampler.sound_held();
}

impl Sampler<'_> {
    /// Keeps what the reading's thread and those beside it have said,
    /// taking nothing on a frame when neither could have said anything.
    fn keep_spoken(&mut self) {
        let mut spoken: Vec<(VoiceKind, String, Spoken)> = Vec::new();
        if self.speech.has_samples() {
            let reading = self.voicing.voice();
            let said = self.speech.take_samples().into_iter();
            spoken.extend(said.map(|(who, said)| (reading, who, said)));
        }
        if !self.sampling.beside.is_empty() {
            for beside in &mut self.sampling.beside {
                let replies = beside.speech.take_replies();
                let (mut clips, mut lines) = (Scratch::default(), TranslationCache::default());
                beside.speech.keep(replies, &mut clips, &mut lines);
                let voice = beside.voice;
                let said = beside.speech.take_samples().into_iter();
                spoken.extend(said.map(|(who, said)| (voice, who, said)));
            }
        }
        for (voice, who, said) in spoken {
            if let Some(key) = self.voicing.key_of(voice, &who) {
                self.clips.insert_as(&key, SAMPLE, &said);
                self.sampling.kept.insert(key, said);
            }
        }
    }

    /// Plays the held speaker's sample where it is built in or kept, or asks
    /// for it.
    fn sound_held(&mut self) {
        let Some(held) = &self.sampling.held else {
            return;
        };
        if held.sample == Sample::Done || held.since.elapsed() < HOLD {
            return;
        }
        let (voice, speaker, sample) = (held.voice, held.speaker, held.sample);
        if !self.sampling.kept.contains_key(&held.key) {
            let found = (held.built_in)
                .and_then(|clip| opus::decode(clip.to_vec()))
                .or_else(|| self.clips.get_as(&held.key, SAMPLE));
            if let Some(said) = found {
                let key = held.key.clone();
                self.sampling.kept.insert(key, said);
            }
        }
        let sampling = &mut *self.sampling;
        let Some(held) = sampling.held.as_mut() else {
            return;
        };
        if let Some(said) = sampling.kept.get(&held.key) {
            self.playing.stopped();
            let speed = self.preferences.settings().speed.factor();
            self.player.preview(Clip::of(said), speed);
            sampling.is_in_sink = true;
            held.sample = Sample::Done;
            return;
        }
        if sample == Sample::Asked {
            return;
        }
        let sample = match self.ask(voice, speaker) {
            Some(true) => Sample::Asked,
            Some(false) => Sample::Due,
            None => Sample::Done,
        };
        if let Some(held) = self.sampling.held.as_mut() {
            held.sample = sample;
        }
    }

    /// Asks for `speaker`'s sample of whichever thread speaks as `voice`,
    /// starting one beside the reading's for another voice on the CPU:
    /// whether the thread took it, or `None` where none ever will.
    fn ask(&mut self, voice: VoiceKind, speaker: &str) -> Option<bool> {
        if voice == self.voicing.voice() {
            return Some(self.speech.ask_sample(speaker));
        }
        if !voice.reads_one_at_a_time() {
            return None;
        }
        let beside = &mut self.sampling.beside;
        let at = if let Some(at) = beside.iter().position(|each| each.voice == voice) {
            at
        } else {
            let (speech, thread) = self.voicing.spawn_beside(voice)?;
            beside.push(Beside {
                voice,
                speech,
                thread,
            });
            beside.len() - 1
        };
        Some(beside[at].speech.ask_sample(speaker))
    }
}

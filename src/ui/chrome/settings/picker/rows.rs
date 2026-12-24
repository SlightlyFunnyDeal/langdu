//! What the voice picker lists: each voice under its heading, every
//! speaker of it under that, narrowed by what is typed.

use crate::client::voice::{Accent, Sex, Speaker, VoiceKind};
use rust_i18n::t;

use crate::ui::book::pieces::{Pieces, Underway};
use crate::ui::chrome::overlay::Skipped;
use crate::ui::text::byte_size;
use crate::ui::voice::voicing::Voicing;

/// Whether a voice's files are there to be read with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    /// They are.
    Here,
    /// A download of this many bytes would bring them.
    Missing(u64),
    /// A download asked for is bringing them.
    Arriving(Underway),
    /// They are not, and no download lands where they are looked for.
    Absent,
}

impl Supply {
    /// How `voice` stands in the session.
    pub fn of(voice: VoiceKind, voicing: &Voicing, pieces: &Pieces) -> Self {
        let models = voicing.models_of(voice);
        if voice.is_fetched_in(&models) {
            return Self::Here;
        }
        let Some(what) = voice.fetched_into(&models) else {
            return Self::Absent;
        };
        match pieces.underway(what) {
            Some(underway) => Self::Arriving(underway),
            None => Self::Missing(pieces.bytes_missing(what)),
        }
    }
}

/// One row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceRow {
    /// A voice's heading, over its speakers.
    Model {
        /// Which voice.
        voice: VoiceKind,
        /// Whether its files are there.
        supply: Supply,
    },
    /// One speaker of a voice.
    Speaker {
        /// Whose speaker.
        voice: VoiceKind,
        /// Who.
        speaker: Speaker,
        /// Whether their voice's files are there, or a pick would bring
        /// them.
        supply: Supply,
        /// Whether they read now.
        is_current: bool,
    },
}

impl VoiceRow {
    /// Whether picking it reads with them, once their voice is there.
    pub const fn is_pickable(self) -> bool {
        match self {
            Self::Model { .. } => false,
            Self::Speaker { supply, .. } => !matches!(supply, Supply::Absent),
        }
    }
}

/// What the list is built from: how each voice stands, in
/// [`VoiceKind::ALL`]'s order, and who reads now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offered {
    /// Whether each voice's files are there.
    pub supplies: [Supply; VoiceKind::ALL.len()],
    /// The voice reading now, and the number it knows its speaker by.
    pub current: (VoiceKind, Option<usize>),
}

impl Offered {
    fn is_current(&self, voice: VoiceKind, speaker: &Speaker) -> bool {
        let (reading, number) = self.current;
        reading == voice && number.is_some() && voice.speaker_number(speaker.name) == number
    }
}

/// Every voice's heading and the speakers of it that `filter` matches, a
/// heading kept while any of its speakers are.
#[must_use]
pub fn voice_rows(offered: &Offered, filter: &str) -> Vec<VoiceRow> {
    let filter = filter.trim().to_lowercase();
    let mut rows = Vec::new();
    for (voice, supply) in VoiceKind::ALL.into_iter().zip(offered.supplies) {
        let heading = heading_of(voice).to_lowercase();
        let speakers: Vec<VoiceRow> = voice
            .speakers()
            .into_iter()
            .filter(|speaker| heading.contains(&filter) || matches(speaker, &filter))
            .map(|speaker| VoiceRow::Speaker {
                voice,
                speaker,
                supply,
                is_current: offered.is_current(voice, &speaker),
            })
            .collect();
        if speakers.is_empty() {
            continue;
        }
        rows.push(VoiceRow::Model { voice, supply });
        rows.extend(speakers);
    }
    rows
}

/// Which rows a pick passes over: every heading, and every speaker of a
/// voice no pick would bring.
#[must_use]
pub fn skipped(rows: &[VoiceRow]) -> Skipped {
    Skipped(rows.iter().map(|row| !row.is_pickable()).collect())
}

/// Whether `speaker`'s name or description contains `filter`.
fn matches(speaker: &Speaker, filter: &str) -> bool {
    speaker.name.contains(filter) || description_of(speaker).to_lowercase().contains(filter)
}

/// A voice's heading: its name, what sets it apart, and what its files would
/// take to bring where they are not there.
pub fn heading_with(voice: VoiceKind, supply: Supply) -> String {
    let voice = heading_of(voice);
    match supply {
        Supply::Here => return voice,
        Supply::Missing(bytes) => {
            t!("voices.missing", voice = voice, size = byte_size(bytes))
        }
        Supply::Arriving(underway) => t!(
            "voices.arriving",
            voice = voice,
            progress = underway.label()
        ),
        Supply::Absent => t!("voices.absent", voice = voice),
    }
    .into_owned()
}

/// A voice's name, and what sets it apart.
fn heading_of(voice: VoiceKind) -> String {
    let said = match voice {
        VoiceKind::Qwen3 => t!("voices.qwen3"),
        VoiceKind::Kokoro => t!("voices.kokoro"),
        VoiceKind::PrimeTts => t!("voices.primetts"),
    };
    format!("{} · {said}", voice.model_name())
}

/// How a speaker sounds, and what colours their Mandarin.
pub fn description_of(speaker: &Speaker) -> String {
    let sex = match speaker.sex {
        Sex::Woman => t!("voices.woman"),
        Sex::Man => t!("voices.man"),
    };
    let Some(accent) = speaker.accent else {
        return sex.into_owned();
    };
    let accent = match accent {
        Accent::Beijing => t!("voices.accent.beijing"),
        Accent::Sichuan => t!("voices.accent.sichuan"),
        Accent::English => t!("voices.accent.english"),
        Accent::Japanese => t!("voices.accent.japanese"),
        Accent::Korean => t!("voices.accent.korean"),
    };
    format!("{sex} · {accent}")
}

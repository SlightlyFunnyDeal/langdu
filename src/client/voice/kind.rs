//! Which voice reads aloud, and where each one is found by default.

use std::path::{Path, PathBuf};

use crate::client::fetch::Fetchable;
use crate::client::files;
use crate::client::paths::in_data;
use crate::client::voice::serve::resident::MODEL_WEIGHTS;
use crate::client::voice::{KOKORO_WEIGHTS, PRIMETTS_WEIGHTS};
use crate::common::command::IN_A_PAGE;

/// Where `langdu fetch` leaves each voice.
const QWEN3_MODELS: &str = "models/qwen3-tts-0.6b";
const KOKORO_MODELS: &str = "models/kokoro-v1_1-zh";
const PRIMETTS_MODELS: &str = "models/primetts-v2_1";

/// The speaker a reader who names none is read to by, chosen by ear from
/// Kokoro's Mandarin voices.
const KOKORO_SPEAKER: &str = "zf_001";

/// The first of `PrimeTTS`'s three speakers.
const PRIMETTS_SPEAKER: &str = "xinran";

/// A voice the reader can be read to by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceKind {
    /// Qwen3-TTS through burn: the most natural, and fast enough only on a
    /// GPU.
    Qwen3,
    /// Kokoro through burn: a mainland voice faster than real time on a
    /// CPU.
    Kokoro,
    /// `PrimeTTS` through burn: a Taiwan voice many times faster than real
    /// time on a CPU, which says where in a sentence it is.
    PrimeTts,
}

impl VoiceKind {
    /// Every voice, in the order a reader is offered them.
    #[cfg(not(target_arch = "wasm32"))]
    pub const ALL: [Self; 3] = [Self::Qwen3, Self::Kokoro, Self::PrimeTts];

    /// The one voice a page has: Qwen3 wants a graphics card, and Kokoro
    /// takes two seconds there to say one.
    #[cfg(target_arch = "wasm32")]
    pub const ALL: [Self; 1] = [Self::PrimeTts];

    /// The voice a reader who has picked none is read to by.
    pub const DEFAULT: Self = if IN_A_PAGE {
        Self::PrimeTts
    } else {
        Self::Kokoro
    };

    /// The voice called `name` on the command line and in the settings.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|voice| voice.name() == name)
    }

    /// What the voice is called on the command line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Qwen3 => "qwen3",
            Self::Kokoro => "kokoro",
            Self::PrimeTts => "primetts",
        }
    }

    /// What its makers call it.
    #[must_use]
    pub const fn model_name(self) -> &'static str {
        match self {
            Self::Qwen3 => "Qwen3",
            Self::Kokoro => "Kokoro",
            Self::PrimeTts => "PrimeTTS",
        }
    }

    /// What `langdu fetch` downloads it as.
    #[must_use]
    pub const fn fetchable(self) -> Fetchable {
        match self {
            Self::Qwen3 => Fetchable::Qwen3,
            Self::Kokoro => Fetchable::Kokoro,
            Self::PrimeTts => Fetchable::PrimeTts,
        }
    }

    /// Where the voice is read from when no directory is named.
    #[must_use]
    pub const fn default_models(self) -> &'static str {
        match self {
            Self::Qwen3 => QWEN3_MODELS,
            Self::Kokoro => KOKORO_MODELS,
            Self::PrimeTts => PRIMETTS_MODELS,
        }
    }

    /// The voice's folder where the fetch leaves it, in the data directory.
    #[must_use]
    pub fn fetched_models(self) -> PathBuf {
        in_data(self.default_models())
    }

    /// What fetches the voice into `models`; none where no fetch lands
    /// there.
    #[must_use]
    pub fn fetched_into(self, models: &Path) -> Option<Fetchable> {
        (self.fetched_models() == models).then(|| self.fetchable())
    }

    /// Who reads when no speaker is named.
    #[must_use]
    pub const fn default_speaker(self) -> &'static str {
        match self {
            Self::Qwen3 => crate::common::voice::DEFAULT_SPEAKER,
            Self::Kokoro => KOKORO_SPEAKER,
            Self::PrimeTts => PRIMETTS_SPEAKER,
        }
    }

    /// Who reads: the speaker `named`, or the voice's own default.
    #[must_use]
    pub fn speaker_or_default(self, named: Option<&str>) -> &str {
        named.unwrap_or_else(|| self.default_speaker())
    }

    /// Whether `langdu fetch` has left it in `models`, by its weights.
    #[must_use]
    pub fn is_fetched_in(self, models: &Path) -> bool {
        let weights = match self {
            Self::Qwen3 => MODEL_WEIGHTS,
            Self::Kokoro => KOKORO_WEIGHTS,
            Self::PrimeTts => PRIMETTS_WEIGHTS,
        };
        files::exists(&models.join(weights))
    }

    /// Whether it speaks one sentence at a time on the CPU, beside the
    /// model the thread holds rather than as it.
    #[must_use]
    pub const fn reads_one_at_a_time(self) -> bool {
        matches!(self, Self::Kokoro | Self::PrimeTts)
    }

    /// Which reading of a text its clips are of, for a voice that reads
    /// through tables of its own that are corrected as they are found
    /// wrong: a clip is kept under it, so a correction is heard.
    #[must_use]
    pub const fn readings(self) -> Option<u32> {
        match self {
            Self::Kokoro => Some(crate::tts::Kokoro::READINGS),
            Self::PrimeTts => Some(crate::tts::PrimeTts::READINGS),
            Self::Qwen3 => None,
        }
    }
}

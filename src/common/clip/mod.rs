//! One sentence's audio, and the codec it is kept in.
//!
//! What a clip is - the scale, then the codec - is one rule, because a
//! clip is made where a voice speaks and read back wherever one is played
//! or written out, and two answers would be a file nothing can give back.

pub mod opus;
mod raised;
mod stretch;

pub use raised::raised;
pub use stretch::stretch;

use std::time::Duration;

/// The scale a sample is stored at. Halves what `f32` costs, and the
/// difference is inaudible at sixteen bits.
const SCALE: f32 = i16::MAX as f32;

/// A sample as a clip keeps it, from one as a voice makes them.
///
/// One rule rather than one per place that narrows a sample, because
/// clamping before the scaling and after it are not the same rule and
/// what encodes a clip has to undo exactly what decodes it.
#[must_use]
pub fn scaled(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * SCALE) as i16
}

/// The reverse, for a sink that wants what it plays in `f32`.
#[must_use]
pub fn unscaled(sample: i16) -> f32 {
    f32::from(sample) / SCALE
}

/// Where a voice was in a sentence at a moment of its clip: by `millis`
/// it has left everything before `byte` of the sentence's text.
///
/// Bytes of the sentence rather than a count of its words, because a clip
/// is found by its sentence's text and the same text may be cut into
/// different words when it is next read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// How far into the sentence's text, in bytes.
    pub byte: u32,
    /// How far into the clip: as the voice made it where a clip is kept,
    /// and as it sounds where one is being played.
    pub millis: u32,
}

/// One sentence's audio, as a voice made it and as it is kept: the
/// samples to play, and the same sound encoded, which is what is written
/// down and what an export carries.
///
/// Both, because a clip is played far more often than it is written and
/// encoding is not cheap enough to do on the way to a sink - and one
/// type, because what the voice hands over and what the cache holds are
/// the same three things, and a second name for them would be a name
/// rather than a type.
#[derive(Debug)]
pub struct Spoken {
    samples: Vec<i16>,
    sample_rate: u32,
    encoded: Vec<u8>,
    marks: Vec<Mark>,
}

impl Spoken {
    /// Takes what a voice just said, at the scale and in the codec a clip
    /// is kept in.
    ///
    /// Made where the voice is rather than where the cache is: a batch of
    /// eight sentences lands in one frame and encoding them would be half
    /// a second of it, where on the thread that spoke them it disappears
    /// into a pass already tens of seconds long.
    ///
    /// `None` where the codec will not take it, which leaves the sentence
    /// unspoken rather than kept as something nothing can play.
    #[must_use]
    pub fn of(samples: &[f32], sample_rate: u32) -> Option<Self> {
        Self::timed(samples, sample_rate, Vec::new())
    }

    /// The same, from a voice that knows where in the sentence it was as
    /// it spoke: `marks` in the order it reached them, which are kept in
    /// the clip's own file.
    #[must_use]
    pub fn timed(samples: &[f32], sample_rate: u32, marks: Vec<Mark>) -> Option<Self> {
        let samples: Vec<i16> = samples.iter().copied().map(scaled).collect();
        let encoded = opus::encode(&samples, sample_rate, &marks)?;
        Some(Self::kept(samples, sample_rate, encoded, marks))
    }

    /// The same, for a clip that arrives already encoded - which is what
    /// reading one back off the disk is.
    #[must_use]
    pub const fn kept(
        samples: Vec<i16>,
        sample_rate: u32,
        encoded: Vec<u8>,
        marks: Vec<Mark>,
    ) -> Self {
        Self {
            samples,
            sample_rate,
            encoded,
            marks,
        }
    }

    /// Where the voice was in the sentence as it spoke, in the order it
    /// got there. None from a voice that does not know.
    #[must_use]
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// The sound itself, at the scale a clip is kept at.
    #[must_use]
    #[cfg(test)]
    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    /// Samples a second the voice made it at.
    #[must_use]
    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The same sound encoded, which is what is written down.
    #[must_use]
    pub fn encoded(&self) -> &[u8] {
        &self.encoded
    }

    /// The encoded sound alone, the rest let go of.
    #[must_use]
    pub fn into_encoded(self) -> Vec<u8> {
        self.encoded
    }

    /// How long it sounds for.
    #[must_use]
    pub fn lasting(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(self.sample_rate))
    }

    /// The samples as a sink wants them.
    #[must_use]
    pub fn played(&self) -> Vec<f32> {
        self.samples.iter().copied().map(unscaled).collect()
    }
}

//! Kokoro, an 82M-parameter voice that speaks on the CPU: a sentence's
//! words and a speaker's number in, samples out, and where in them each
//! word was left.

mod adain;
mod albert;
mod config;
mod decoder;
mod duration;
mod generator;
mod pitch;
mod source;
#[cfg(test)]
mod tests;
pub mod text;
mod text_encoder;
mod voices;

use burn::prelude::*;

use self::albert::Albert;
use self::config::KokoroConfig;
use self::decoder::Decoder;
use self::duration::{DurationEncoder, Durations};
use self::pitch::Intonation;
use self::source::Source;
use self::text::{Spelled, Text};
use self::text_encoder::TextEncoder;
use self::voices::Voices;
use crate::tts::frames::frames_of;
use crate::tts::layers::Linear;
use crate::tts::noise::{NOISE_SEED, Noise};
use crate::tts::prompt::channel;
use crate::tts::stft::Stft;
use crate::tts::text::{composed, pieces};
use crate::tts::weights::Weights;
use crate::tts::{Error, Said};

/// What a Kokoro voice is loaded from, each file as its bytes.
#[derive(Debug)]
pub struct KokoroFiles<'a> {
    /// The checkpoint's `config.json`: its shape and its symbols.
    pub config: &'a [u8],
    /// `model.safetensors`, the tensors under the names upstream published
    /// them with.
    pub weights: Vec<u8>,
    /// Every speaker's styles, a row for each length of utterance:
    /// little-endian `f32`, `[speakers, rows, width]`.
    pub voices: &'a [u8],
    /// `word phoneme phoneme ...` files, a later one's entries winning.
    pub lexicons: &'a [&'a [u8]],
    /// `OpenFst` rules that write digits out as words, in the order a text
    /// is put through them.
    pub rules: &'a [&'a [u8]],
}

/// A Kokoro voice, loaded.
#[derive(Debug)]
pub struct Kokoro {
    text: Text,
    voices: Voices,
    albert: Albert,
    /// From the BERT's width to the predictor's.
    narrowed: Linear,
    text_encoder: TextEncoder,
    duration_encoder: DurationEncoder,
    durations: Durations,
    intonation: Intonation,
    source: Source,
    stft: Stft,
    decoder: Decoder,
    /// The ids an utterance is cut after, the best kind first.
    breaks: [Vec<u32>; 3],
    /// Samples spoken for each frame a phoneme lasts: two pitch values a
    /// frame.
    samples_a_frame: usize,
    device: Device,
}

/// What the phonemes of an utterance are given to the model between, and
/// how many of the model's positions that takes.
const PAD: u32 = 0;
const PADS: usize = 2;

/// What the decoder is driven by: how long each phoneme lasts, and what is
/// said over those frames.
#[derive(Debug, Clone)]
pub struct Prosody {
    /// The BERT's reading of the phonemes at the predictor's width,
    /// `[1, phonemes, width]`.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "read by the parity test against the reference's activations"
        )
    )]
    pub encoded: Tensor<3>,
    /// Frames each phoneme lasts.
    pub durations: Vec<usize>,
    /// The pitch in hertz, two values a frame: `[1, 2 * frames]`.
    pub pitch: Tensor<2>,
    /// The energy, two values a frame: `[1, 2 * frames]`.
    pub energy: Tensor<2>,
    /// The text encoder's features, each phoneme's held for the frames it
    /// lasts: `[1, width, frames]`.
    pub aligned: Tensor<3>,
}

impl Kokoro {
    /// Samples a second of what is spoken.
    pub const SAMPLE_RATE: u32 = 24_000;

    /// Which reading of a text [`say`](Self::say) gives, raised whenever a
    /// sentence comes to be said, or its words placed, differently, whether
    /// by a change here or in the tones it is told: what a clip kept from it
    /// is told apart from a later one by.
    pub const READINGS: u32 = 3;

    /// Loads a voice from its files.
    ///
    /// # Errors
    ///
    /// The configuration does not parse, the weights do not read, the two
    /// disagree about which tensors the model is made of, or the voices,
    /// a lexicon or a rule file is not what the checkpoint goes with.
    pub fn load(files: KokoroFiles<'_>, device: &Device) -> Result<Self, Error> {
        let config = KokoroConfig::parse(files.config)?;
        let mut weights = Weights::read(files.weights, device)?;
        let albert = Albert::read(&mut weights, &config.albert)?;
        let styles = albert.reach().saturating_sub(PADS);
        let text = Text::read(files.config, files.lexicons, files.rules)?;
        let kokoro = Self {
            breaks: text.breaks(),
            text,
            voices: Voices::read(files.voices, styles, 2 * config.style_dim)?,
            albert,
            narrowed: Linear::read(&mut weights, "bert_encoder.module")?,
            text_encoder: TextEncoder::read(&mut weights, config.n_layer)?,
            duration_encoder: DurationEncoder::read(&mut weights, config.n_layer)?,
            durations: Durations::read(&mut weights)?,
            intonation: Intonation::read(&mut weights)?,
            source: Source::read(&mut weights, config.vocoder.samples_per_step())?,
            stft: Stft::new(config.vocoder.n_fft, config.vocoder.hop, device),
            decoder: Decoder::read(&mut weights, &config.vocoder)?,
            samples_a_frame: 2 * config.vocoder.samples_per_step(),
            device: device.clone(),
        };
        weights.finish()?;
        Ok(kokoro)
    }

    /// How many speakers the voice has, numbered from zero.
    #[must_use]
    pub const fn speakers(&self) -> usize {
        self.voices.speakers()
    }

    /// `words`, which are a sentence in order and whole, as the voice reads
    /// them: its per cent signs and digits written out, its punctuation
    /// folded, and its words looked up in the lexicons. `tones` holds the
    /// tone to say each of their characters in, where it is not the
    /// lexicons', and may be empty for none.
    #[must_use]
    pub fn spell(&self, words: &[&str], tones: &[Option<u8>]) -> Spelled {
        self.text.spell(words, tones)
    }

    /// The samples `words` are spoken as by `speaker`, at
    /// [`SAMPLE_RATE`](Self::SAMPLE_RATE), and where in them each word
    /// ends. `tones` are as [`spell`](Self::spell) takes them. `pace` is how
    /// fast, against the pace the checkpoint was trained to speak at: one
    /// for that, less for slower. A sentence of more phonemes than can be
    /// said at once is said in pieces, cut where it pauses, and one with no
    /// word the lexicons hold is none.
    ///
    /// # Errors
    ///
    /// The speaker is not one the voice has, or the pace is not above
    /// zero.
    pub fn say(
        &self,
        words: &[&str],
        tones: &[Option<u8>],
        speaker: usize,
        pace: f32,
    ) -> Result<Option<Said>, Error> {
        let spelled = self.spell(words, tones);
        if spelled.ids.is_empty() {
            return Ok(None);
        }
        let mut samples = Vec::new();
        let mut left_at = Vec::with_capacity(spelled.ids.len());
        let mut said = 0;
        for piece in pieces(&spelled.ids, self.voices.rows(), &self.breaks) {
            let style = self.voices.style(speaker, piece.len())?;
            let (spoken, durations) =
                self.synthesize(&[&[PAD], piece, &[PAD]].concat(), style, pace)?;
            samples.push(spoken);
            let mut frames = durations[0];
            for lasting in &durations[1..=piece.len()] {
                frames += lasting;
                left_at.push(said + frames * self.samples_a_frame);
            }
            said += durations.iter().sum::<usize>() * self.samples_a_frame;
        }
        Ok(Some(Said {
            samples: Tensor::cat(samples, 0),
            leaves: composed(&spelled.ends, &left_at),
        }))
    }

    /// The prosody of `ids`, the phonemes between their two pads, spoken in
    /// `style`: one speaker's row for an utterance of that many phonemes.
    /// `pace` is how fast, one being the pace the checkpoint was trained
    /// to speak at.
    ///
    /// # Errors
    ///
    /// There are no ids, or more than the checkpoint has positions for, or
    /// the pace is not above zero.
    ///
    /// # Panics
    ///
    /// The style is not the width the checkpoint was trained with.
    pub fn prosody(&self, ids: &[u32], style: &[f32], pace: f32) -> Result<Prosody, Error> {
        if pace <= 0.0 || pace.is_nan() {
            return Err(Error::Request(format!(
                "a pace of {pace}, where only one above zero can be kept"
            )));
        }
        let reach = self.albert.reach();
        if ids.is_empty() || ids.len() > reach {
            return Err(Error::Request(format!(
                "{} phonemes, where one to {reach} can be spoken at a time",
                ids.len()
            )));
        }
        let ids = channel(ids, &self.device);
        let [_, style] = self.halves(style);
        let encoded = self.narrowed.forward(self.albert.forward(ids.clone()));
        let read = self.duration_encoder.forward(encoded.clone(), &style);
        let durations = self.durations.of(read.clone(), pace);
        let frames = frames_of(&durations, &self.device);
        let (pitch, energy) = self
            .intonation
            .forward(read.select(1, frames.clone()), &style);
        let aligned = self.text_encoder.forward(ids).select(1, frames);
        Ok(Prosody {
            encoded,
            durations,
            pitch,
            energy,
            aligned: aligned.swap_dims(1, 2),
        })
    }

    /// The waveform the vocoder is excited with for `pitch`, `[1, 2 *
    /// frames]`: a sample for each one spoken, `[1, samples]`. `noise` is
    /// drawn once for each harmonic of each sample, in that order, and is
    /// what an unvoiced sound is made of.
    #[must_use]
    pub fn excitation(&self, pitch: &Tensor<2>, noise: impl FnMut() -> f64) -> Tensor<2> {
        let pitch: Vec<f32> = pitch.to_data().iter().collect();
        let samples = self.source.excite(&pitch, noise);
        Tensor::<1>::from_floats(samples.as_slice(), &self.device).unsqueeze()
    }

    /// The spectrum spoken for `prosody` in `style`, as the vocoder's last
    /// convolution leaves it: `[1, 2 * bins, frames of the transform]`, the
    /// logarithm of each bin's magnitude and then what each bin's phase is
    /// the sine of. `excited` is the transform of the excitation, each
    /// bin's magnitude and then each bin's phase.
    ///
    /// # Panics
    ///
    /// The style is not the width the checkpoint was trained with, or the
    /// excitation is not the one for this prosody's pitch.
    #[must_use]
    pub fn spectrum(&self, prosody: &Prosody, style: &[f32], excited: &Tensor<3>) -> Tensor<3> {
        let [style, _] = self.halves(style);
        self.decoder.forward(
            prosody.aligned.clone(),
            [prosody.pitch.clone(), prosody.energy.clone()],
            &style,
            excited,
        )
    }

    /// The samples `ids` are spoken as in `style` at `pace`, and the
    /// frames each id lasts.
    fn synthesize(
        &self,
        ids: &[u32],
        style: &[f32],
        pace: f32,
    ) -> Result<(Tensor<1>, Vec<usize>), Error> {
        let prosody = self.prosody(ids, style, pace)?;
        let mut noise = Noise::seeded(NOISE_SEED);
        let excitation = self.excitation(&prosody.pitch, || noise.draw());
        let excited = self.stft.forward(excitation);
        let spoken = self.stft.spoken(self.spectrum(&prosody, style, &excited));
        Ok((spoken, prosody.durations))
    }

    /// A style row's two halves: what steers the decoder, then what
    /// steers the prosody.
    fn halves(&self, style: &[f32]) -> [Tensor<2>; 2] {
        let (decoder, prosody) = style.split_at(style.len() / 2);
        [decoder, prosody].map(|half| Tensor::<1>::from_floats(half, &self.device).unsqueeze())
    }
}

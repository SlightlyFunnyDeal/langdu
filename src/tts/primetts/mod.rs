//! `PrimeTTS` v2.1, three Taiwan voices that speak on the CPU: symbols and a
//! speaker's number in, samples out.
//!
//! The network is a VITS whose decoder speaks in sub-bands: an encoder
//! says what each symbol sounds like and a predictor how long it lasts, a
//! flow puts that in the speaker's voice, and a decoder spells out the
//! spectra a filter bank makes samples of.

mod config;
mod decoder;
mod duration;
mod encoder;
mod flow;
mod pqmf;
#[cfg(test)]
mod tests;
mod text;

use burn::prelude::*;

use self::config::PrimeConfig;
use self::decoder::Decoder;
use self::duration::Durations;
use self::encoder::Encoder;
use self::flow::Flow;
use self::pqmf::Bank;
pub use self::text::Spelling;
use self::text::Text;
use crate::tts::frames::frames_of;
use crate::tts::noise::{NOISE_SEED, Noise};
use crate::tts::prompt::channel;
use crate::tts::stft::Stft;
use crate::tts::text::{composed, pieces};
use crate::tts::weights::Weights;
use crate::tts::{Error, Said};

/// What a `PrimeTTS` voice is loaded from, each file as its bytes.
#[derive(Debug)]
pub struct PrimeTtsFiles<'a> {
    /// The checkpoint's `config.json`.
    pub config: &'a [u8],
    /// `model.safetensors`, the tensors under the names their modules gave
    /// them.
    pub weights: Vec<u8>,
    /// `symbol_table.json`: each symbol's row in the encoder's table.
    pub symbols: &'a [u8],
    /// `lexicon.json`: Taiwan readings in zhuyin, by character and by
    /// phrase.
    pub lexicon: &'a [u8],
    /// `cmudict.dict`: English words in `ARPAbet`.
    pub english: &'a [u8],
    /// `OpenFst` rules that write digits out as words, in the order a text
    /// is put through them.
    pub rules: &'a [&'a [u8]],
}

/// An utterance as the network takes it: every symbol with its tone and
/// its language, the blank before, between and after them.
#[derive(Debug, Clone, Copy)]
pub struct Phones<'a> {
    /// Each symbol's row in the symbol table.
    pub ids: &'a [u32],
    /// Each symbol's tone, or an English vowel's stress.
    pub tones: &'a [u32],
    /// Each symbol's language.
    pub languages: &'a [u32],
}

/// What is said for each symbol before a speaker's voice is put on it, and
/// how long that speaker holds each.
#[derive(Debug, Clone)]
pub struct Prior {
    /// `[1, width, symbols]`.
    pub mean: Tensor<3>,
    /// The logarithm of how far from the mean a frame may be drawn,
    /// `[1, width, symbols]`.
    pub log_scale: Tensor<3>,
    /// Frames each symbol lasts.
    pub durations: Vec<usize>,
}

/// How much of the spread a frame is drawn across: the scale the authors
/// publish the voice with.
const NOISE_SCALE: f64 = 0.667;

/// The blank the network is given before, between and after the symbols
/// of an utterance.
const BLANK: u32 = 0;

/// The most symbols said at once, which is what the voice was trained on
/// at its longest; a longer sentence is said in pieces, cut where it
/// pauses.
const REACH: usize = 400;

/// A `PrimeTTS` voice, loaded.
#[derive(Debug)]
pub struct PrimeTts {
    encoder: Encoder,
    durations: Durations,
    flow: Flow,
    decoder: Decoder,
    bank: Bank,
    text: Text,
    /// The rows an utterance is cut after, the best kind first.
    breaks: Vec<Vec<u32>>,
    /// A row for each speaker.
    speakers: Tensor<2>,
    /// Samples spoken for each frame a symbol lasts.
    samples_a_frame: usize,
    device: Device,
}

impl PrimeTts {
    /// Samples a second of what is spoken.
    pub const SAMPLE_RATE: u32 = 16_000;

    /// Which reading of a text [`say`](Self::say) gives, raised whenever a
    /// sentence comes to be said differently: what a clip kept from it is
    /// told apart from a later one by.
    pub const READINGS: u32 = text::READINGS;

    /// Loads a voice from its files.
    ///
    /// # Errors
    ///
    /// The configuration does not parse or is of a voice at another rate,
    /// the weights do not read, the two disagree about which tensors the
    /// model is made of, or the symbols, the lexicon, the dictionary or a
    /// rule file is not what it is named as.
    pub fn load(files: PrimeTtsFiles<'_>, device: &Device) -> Result<Self, Error> {
        let config = PrimeConfig::parse(files.config)?.model;
        let text = Text::read(&files)?;
        let mut weights = Weights::read(files.weights, device)?;
        let stft = Stft::new(config.vocoder.n_fft, config.vocoder.hop, device);
        let voice = Self {
            breaks: text.breaks(),
            text,
            samples_a_frame: config.vocoder.samples_per_step() * config.subbands,
            speakers: weights.take("emb_g.weight")?,
            encoder: Encoder::read(&mut weights, config.n_layers, config.n_heads)?,
            durations: Durations::read(&mut weights)?,
            flow: Flow::read(&mut weights)?,
            decoder: Decoder::read(&mut weights, &config.vocoder)?,
            bank: Bank::new(stft, config.subbands, device),
            device: device.clone(),
        };
        weights.finish()?;
        Ok(voice)
    }

    /// How many speakers the voice has, numbered from zero.
    #[must_use]
    pub fn speakers(&self) -> usize {
        self.speakers.dims()[0]
    }

    /// `words`, which are a sentence in order and whole, as the voice says
    /// them: its digits written out, its characters read by the lexicon
    /// with no phrase read across the end of a word, and its English
    /// looked up or spelled out.
    #[must_use]
    pub fn spell(&self, words: &[&str]) -> Spelling {
        self.text.spell(words)
    }

    /// The samples `words` are spoken as by `speaker`, at
    /// [`SAMPLE_RATE`](Self::SAMPLE_RATE), and where in them each word
    /// ends. `pace` is how fast, against the pace the checkpoint was
    /// trained to speak at: one for that, less for slower. A sentence of
    /// more symbols than can be said at once is said in pieces, cut where
    /// it pauses, and one nothing is read aloud of is none.
    ///
    /// # Errors
    ///
    /// The speaker is not one the voice has, the pace is not above zero,
    /// or no symbol of a piece was predicted to last, which is
    /// [`Error::Silent`].
    pub fn say(&self, words: &[&str], speaker: usize, pace: f32) -> Result<Option<Said>, Error> {
        let spelling = self.spell(words);
        if !spelling.unread.is_empty() {
            tracing::warn!(unread = spelling.unread, "nothing is said for these");
        }
        if !spelling.is_voiced {
            return Ok(None);
        }
        let mut samples = Vec::new();
        let mut left_at = Vec::with_capacity(spelling.ids.len());
        let mut said = 0;
        for piece in pieces(&spelling.ids, REACH, &self.breaks) {
            let from = left_at.len();
            let symbols = from..from + piece.len();
            let phones = [
                piece,
                &spelling.tones[symbols.clone()],
                &spelling.languages[symbols],
            ]
            .map(blanked);
            let phones = Phones {
                ids: &phones[0],
                tones: &phones[1],
                languages: &phones[2],
            };
            let prior = self.prior(&phones, speaker, pace)?;
            let mut noise = Noise::seeded(NOISE_SEED);
            let latent = self.latent(&prior, speaker, || noise.draw())?;
            samples.push(self.speak(self.spectrum(latent)));
            let mut frames = prior.durations[0];
            for symbol_and_blank in prior.durations[1..].chunks(2) {
                frames += symbol_and_blank.iter().sum::<usize>();
                left_at.push(said + frames * self.samples_a_frame);
            }
            said += frames * self.samples_a_frame;
        }
        Ok(Some(Said {
            samples: Tensor::cat(samples, 0),
            leaves: composed(&spelling.ends, &left_at),
        }))
    }

    /// What is said for each of `phones`, and how long `speaker` holds
    /// each at `pace`, one being the pace the checkpoint was trained to
    /// speak at.
    ///
    /// # Errors
    ///
    /// There are no symbols, the tones or the languages are not one a
    /// symbol, one of them is past what the checkpoint has a row for, the
    /// speaker is not one the voice has, or the pace is not above zero.
    pub fn prior(&self, phones: &Phones<'_>, speaker: usize, pace: f32) -> Result<Prior, Error> {
        if pace <= 0.0 || pace.is_nan() {
            return Err(Error::Request(format!(
                "a pace of {pace}, where only one above zero can be kept"
            )));
        }
        let speaker = self.speaker(speaker)?;
        let given = [phones.ids, phones.tones, phones.languages];
        if phones.ids.is_empty() || given.iter().any(|each| each.len() != phones.ids.len()) {
            return Err(Error::Request(format!(
                "{} symbols with {} tones and {} languages, where each symbol has one of each",
                phones.ids.len(),
                phones.tones.len(),
                phones.languages.len()
            )));
        }
        for (rows, reach) in given.iter().zip(self.encoder.reach()) {
            if let Some(past) = rows.iter().find(|&&row| row as usize >= reach) {
                return Err(Error::Request(format!("row {past} of a table of {reach}")));
            }
        }
        let encoded = self
            .encoder
            .forward(given.map(|rows| channel(rows, &self.device)));
        Ok(Prior {
            durations: self.durations.of(encoded.hidden, speaker, pace),
            mean: encoded.mean,
            log_scale: encoded.log_scale,
        })
    }

    /// What the decoder speaks from, `[1, width, frames]`: each symbol of
    /// `prior` held for the frames it lasts, a draw of `noise` away from
    /// its mean, and put in `speaker`'s voice. `noise` is drawn once for
    /// each frame of each channel, a channel at a time.
    ///
    /// # Errors
    ///
    /// The speaker is not one the voice has, or the symbols last no frames
    /// between them, which is [`Error::Silent`].
    pub fn latent(
        &self,
        prior: &Prior,
        speaker: usize,
        mut noise: impl FnMut() -> f64,
    ) -> Result<Tensor<3>, Error> {
        let speaker = self.speaker(speaker)?;
        let frames: usize = prior.durations.iter().sum();
        if frames == 0 {
            return Err(Error::Silent);
        }
        let held = frames_of(&prior.durations, &self.device);
        let [_, width, _] = prior.mean.dims();
        let drawn: Vec<f32> = (0..width * frames).map(|_| noise() as f32).collect();
        let drawn =
            Tensor::<1>::from_floats(drawn.as_slice(), &self.device).reshape([1, width, frames]);
        let spread = prior.log_scale.clone().select(2, held.clone()).exp() * NOISE_SCALE;
        let placed = prior.mean.clone().select(2, held) + drawn * spread;
        Ok(self.flow.reversed(placed, &speaker))
    }

    /// The spectra spoken for `latent`, as the decoder's last convolution
    /// leaves them: `[1, channels, steps]`, for each sub-band in turn the
    /// logarithm of each bin's magnitude and then what each bin's phase is
    /// the sine of.
    #[must_use]
    pub fn spectrum(&self, latent: Tensor<3>) -> Tensor<3> {
        self.decoder.forward(latent)
    }

    /// The samples `spectrum` spells out.
    #[must_use]
    pub fn speak(&self, spectrum: Tensor<3>) -> Tensor<1> {
        self.bank.spoken(spectrum)
    }

    /// A speaker's row, `[1, width, 1]`.
    fn speaker(&self, speaker: usize) -> Result<Tensor<3>, Error> {
        let speakers = self.speakers();
        if speaker >= speakers {
            return Err(Error::Request(format!(
                "speaker {speaker}, where the voice has {speakers}"
            )));
        }
        Ok(self.speakers.clone().narrow(0, speaker, 1).unsqueeze_dim(2))
    }
}

/// `rows` with the blank before, between and after them.
fn blanked(rows: &[u32]) -> Vec<u32> {
    let mut blanked = Vec::with_capacity(2 * rows.len() + 1);
    blanked.push(BLANK);
    for &row in rows {
        blanked.extend([row, BLANK]);
    }
    blanked
}

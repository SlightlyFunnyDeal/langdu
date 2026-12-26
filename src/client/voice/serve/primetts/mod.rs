//! `PrimeTTS`, the Taiwan voice that needs no GPU: read from the files
//! `langdu fetch primetts` leaves and spoken on the CPU, a sentence at a
//! time and many times faster than a reader listens. It knows how long it
//! holds every symbol, so its clips say where in the sentence it was.

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;

use crate::common::clip::{Spoken, raised};
use crate::reader::Reader;
use crate::tts::{PrimeTts, PrimeTtsFiles};
use burn::prelude::Device;

use crate::client::voice::serve::wording::{not_a_speaker, unloadable, unspeakable};
use crate::client::voice::serve::{marks, samples, slices, unencodable, voice_file};
use crate::client::voice::{Checkpoints, MODEL_CONFIG, PRIMETTS_WEIGHTS, VoiceKind};

/// How fast the voice reads, against the pace it was trained to speak at.
/// A clip is not kept under it, so changing it means raising the clips'
/// version.
const PACE: f32 = 1.0;

/// What `langdu fetch primetts` leaves beside the configuration and the
/// weights: the symbols the voice was trained on, the lexicon and the
/// pronouncing dictionary a text is read by, and the rules that write a
/// date and a count out as words, in that order.
const SYMBOLS: &str = "symbol_table.json";
const LEXICON: &str = "lexicon.json";
const ENGLISH: &str = "cmudict.dict";
const RULES: [&str; 2] = ["date-zh.fst", "number-zh.fst"];

/// `PrimeTTS`, loaded, with all three speakers.
pub struct PrimeVoice {
    prime: PrimeTts,
    /// What a sentence is cut into words by, and put into Traditional
    /// through.
    pub(super) reader: Arc<Reader>,
}

impl PrimeVoice {
    /// What every clip is kept at: half as fast again as the voice makes
    /// its samples, which is what the codec takes.
    pub const RATE: u32 = PrimeTts::SAMPLE_RATE / 2 * 3;

    /// Loads the voice the checkpoints name.
    ///
    /// # Errors
    ///
    /// Its speaker is not one it has, one of its files is not where it
    /// was named, or they are not a voice.
    pub fn open(checkpoints: &Checkpoints, reader: Arc<Reader>) -> Result<Self, String> {
        Self::speaker(&checkpoints.speaker)?;
        let read = |name: &str| voice_file(checkpoints, name);
        Self::of(read, &checkpoints.models, reader)
    }

    /// The voice in the files `read` gives by name, which a failure says were
    /// in `dir`.
    ///
    /// # Errors
    ///
    /// `read` gave none for a name, or they are not a voice.
    pub fn of(
        mut read: impl FnMut(&str) -> Result<Vec<u8>, String>,
        dir: &Path,
        reader: Arc<Reader>,
    ) -> Result<Self, String> {
        let rules = [read(RULES[0])?, read(RULES[1])?];
        let files = PrimeTtsFiles {
            config: &read(MODEL_CONFIG)?,
            weights: read(PRIMETTS_WEIGHTS)?,
            symbols: &read(SYMBOLS)?,
            lexicon: &read(LEXICON)?,
            english: &read(ENGLISH)?,
            rules: &slices(&rules),
        };
        let prime = PrimeTts::load(files, &Device::flex()).map_err(|why| unloadable(dir, &why))?;
        Ok(Self { prime, reader })
    }

    /// The number the checkpoint knows `spelled` by.
    ///
    /// # Errors
    ///
    /// It is not one of the checkpoint's speakers.
    pub fn speaker(spelled: &str) -> Result<usize, String> {
        let voice = VoiceKind::PrimeTts;
        voice.speaker_number(spelled).ok_or_else(|| {
            let speakers = voice.speakers();
            not_a_speaker(spelled, speakers.iter().map(|known| known.name))
        })
    }

    /// One sentence by the speaker the checkpoint numbers `speaker`, read
    /// word by word as the reader cuts it, with a mark where the voice
    /// leaves each word.
    ///
    /// # Errors
    ///
    /// The voice could not say it, or the codec would not keep it.
    pub fn say(&self, sentence: &str, speaker: usize) -> Result<Spoken, String> {
        let spans = self.reader.words(sentence);
        let words: Vec<Cow<'_, str>> = spans
            .iter()
            .map(|span| self.reader.traditional(&sentence[span.clone()]))
            .collect();
        let words: Vec<&str> = words.iter().map(Cow::as_ref).collect();
        let said = match self.prime.say(&words, speaker, PACE) {
            Ok(Some(said)) => said,
            // An ornament or a bare symbol is a clip of no length rather
            // than a failure, so a page is read on past it.
            Ok(None) => return Spoken::of(&[], Self::RATE).ok_or_else(unencodable),
            Err(why) => return Err(unspeakable(sentence, why)),
        };
        let samples = samples(said.samples).map_err(|why| unspeakable(sentence, why))?;
        let marks = marks(&spans, &said.leaves, PrimeTts::SAMPLE_RATE);
        Spoken::timed(&raised(&samples), Self::RATE, marks).ok_or_else(unencodable)
    }
}

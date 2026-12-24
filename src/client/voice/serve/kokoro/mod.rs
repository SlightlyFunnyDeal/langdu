//! Kokoro, the voice that needs no GPU: read from the files `langdu fetch
//! kokoro` leaves and spoken on the CPU, whatever the resident model runs
//! on, several times faster than a reader listens.

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use crate::common::clip::Spoken;
use crate::reader::{Reader, Run, syllable_tone};
use crate::tts::{Kokoro, KokoroFiles};
use burn::prelude::Device;
use rust_i18n::t;

use crate::client::voice::serve::wording::{unloadable, unspeakable};
use crate::client::voice::serve::{marks, samples, slices, unencodable, voice_file, voice_files};
use crate::client::voice::{Checkpoints, KOKORO_WEIGHTS, MODEL_CONFIG, VoiceKind};

/// How fast Kokoro reads, against the pace it was trained to speak at:
/// chosen by ear, the trained pace being a little quick to follow. A clip
/// is not kept under it, so changing it means raising the clips' version.
const PACE: f32 = 0.85;

/// What `langdu fetch kokoro` leaves beside the configuration and the
/// weights: every speaker's styles, the lexicons a text is read by, and the
/// rules that write a date and a count out as words, in that order.
pub(in crate::client::voice) const VOICES: &str = "voices.bin";
pub(in crate::client::voice) const LEXICONS: [&str; 2] = ["lexicon-us-en.txt", "lexicon-zh.txt"];
pub(in crate::client::voice) const RULES: [&str; 2] = ["date-zh.fst", "number-zh.fst"];

/// Kokoro, loaded, with every speaker's styles.
pub struct KokoroVoice {
    kokoro: Kokoro,
    /// What a sentence is put into Simplified through.
    pub(super) reader: Arc<Reader>,
}

impl KokoroVoice {
    /// What every clip is spoken at.
    pub const RATE: u32 = Kokoro::SAMPLE_RATE;

    /// Loads the voice the checkpoints name, refusing a speaker it does not
    /// have where the reader will see why rather than at every sentence.
    ///
    /// # Errors
    ///
    /// Its speaker is not one it has, one of its files is not where it was
    /// named, or they are not a voice.
    pub fn open(checkpoints: &Checkpoints, reader: Arc<Reader>) -> Result<Self, String> {
        let read = |name: &str| voice_file(checkpoints, name);
        let lexicons = voice_files(checkpoints, &LEXICONS)?;
        let rules = voice_files(checkpoints, &RULES)?;
        let files = KokoroFiles {
            config: &read(MODEL_CONFIG)?,
            weights: read(KOKORO_WEIGHTS)?,
            voices: &read(VOICES)?,
            lexicons: &slices(&lexicons),
            rules: &slices(&rules),
        };
        let kokoro = Kokoro::load(files, &Device::flex())
            .map_err(|why| unloadable(&checkpoints.models, &why))?;
        let voice = Self { kokoro, reader };
        voice.speaker(&checkpoints.speaker)?;
        Ok(voice)
    }

    /// The number its voices file knows `spelled` by.
    ///
    /// # Errors
    ///
    /// It is neither a speaker's name nor a number the file holds.
    pub fn speaker(&self, spelled: &str) -> Result<usize, String> {
        let number = VoiceKind::Kokoro
            .speaker_number(spelled)
            .ok_or_else(|| t!("voice.speaker-unknown", speaker = spelled).into_owned())?;
        let speakers = self.kokoro.speakers();
        if number >= speakers {
            let refusal = t!(
                "voice.no-such-speaker",
                speaker = spelled,
                speakers = speakers
            );
            return Err(refusal.into_owned());
        }
        Ok(number)
    }

    /// One sentence by the speaker its voices file numbers `speaker`, read
    /// word by word as the reader cuts it, the way the voice's lexicons
    /// read it, with a mark where the voice leaves each word.
    ///
    /// # Errors
    ///
    /// The voice could not say it, or the codec would not keep it.
    pub fn say(&self, sentence: &str, speaker: usize) -> Result<Spoken, String> {
        let (spans, words) = spoken_words(&self.reader, sentence);
        let words: Vec<&str> = words.iter().map(Cow::as_ref).collect();
        let tones = tones(&self.reader, sentence, &spans, &words);
        let said = match self.kokoro.say(&words, &tones, speaker, PACE) {
            Ok(Some(said)) => said,
            // An ornament or a bare symbol is a clip of no length rather
            // than a failure, so a page is read on past it.
            Ok(None) => return Spoken::of(&[], Self::RATE).ok_or_else(unencodable),
            Err(why) => return Err(unspeakable(sentence, why)),
        };
        let samples = samples(said.samples).map_err(|why| unspeakable(sentence, why))?;
        let marks = marks(&spans, &said.leaves, Self::RATE);
        Spoken::timed(&samples, Self::RATE, marks).ok_or_else(unencodable)
    }
}

/// The words of a sentence as the reader cuts them, and each as the voice
/// is handed it: in Simplified, where its lexicons hold a phrase only that
/// way.
fn spoken_words<'a>(
    reader: &'a Reader,
    sentence: &'a str,
) -> (Vec<Range<usize>>, Vec<Cow<'a, str>>) {
    let spans = reader.words(sentence);
    let words = spans
        .iter()
        .map(|span| reader.simplified(&sentence[span.clone()]))
        .collect();
    (spans, words)
}

/// For each character of the words at `spans`, which are the sentence whole,
/// the tone it is said in where that is not its own in `handed`, the words
/// as the voice is handed them. Its lexicons know how a phrase of theirs is
/// said, but not that a tone changes before the next word, nor that a
/// character was another before it was in Simplified: 隻, zhī, reaches it as
/// 只, zhǐ.
fn tones(
    reader: &Reader,
    sentence: &str,
    spans: &[Range<usize>],
    handed: &[&str],
) -> Vec<Option<u8>> {
    let cited = |word: &str| -> Vec<Option<u8>> {
        let syllables = reader.syllables(word).into_iter();
        syllables
            .map(|syllable| syllable.and_then(syllable_tone))
            .collect()
    };
    let mut run = Run::default();
    let mut as_handed = Vec::with_capacity(sentence.len());
    for (span, handed) in spans.iter().zip(handed) {
        let word = &sentence[span.clone()];
        run.push(word, cited(word));
        as_handed.extend(cited(handed));
    }
    let said = run.spoken().into_iter().zip(as_handed);
    said.map(|(said, handed)| said.filter(|_| said != handed))
        .collect()
}

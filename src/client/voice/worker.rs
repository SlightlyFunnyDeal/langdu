//! The voice as a page's worker holds it: read from the files the browser
//! kept, which the worker's script hands over.

use std::path::Path;
use std::sync::Arc;

use crate::client::fetch::page::unpacked;
use crate::client::paths::data_dir;
use crate::client::shelf::load_reader;
use crate::client::voice::VoiceKind;
use crate::client::voice::serve::PrimeVoice;
use crate::common::clip::Spoken;

/// The voice, and until it is read what it is read from.
#[derive(Default)]
pub struct Worker {
    /// Each file, by the name the voice asks for it by.
    files: Vec<(&'static str, Vec<u8>)>,
    voice: Option<PrimeVoice>,
}

impl Worker {
    /// Samples a second of all it says.
    pub const RATE: u32 = PrimeVoice::RATE;

    /// Takes the file published at `url`, if it is one of the voice's.
    ///
    /// # Errors
    ///
    /// It is the model, and does not read as one.
    pub fn take(&mut self, url: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.files.extend(unpacked(url, bytes)?);
        Ok(())
    }

    /// Reads the voice from the files taken, which are let go of.
    ///
    /// # Errors
    ///
    /// One is missing, or they are not a voice.
    pub fn open(&mut self) -> Result<(), String> {
        let mut files = std::mem::take(&mut self.files);
        let handed = |name: &str| {
            let at = files.iter().position(|(held, _)| *held == name);
            at.map(|at| files.swap_remove(at).1)
                .ok_or_else(|| format!("{name} is missing"))
        };
        let (reader, _) = load_reader(None, &[], &data_dir(), None)?;
        let dir = Path::new(VoiceKind::PrimeTts.model_name());
        self.voice = Some(PrimeVoice::of(handed, dir, Arc::new(reader))?);
        Ok(())
    }

    /// `sentence` as `speaker` says it.
    ///
    /// # Errors
    ///
    /// The voice is not read, has no such speaker, or could not say it.
    pub fn say(&self, speaker: &str, sentence: &str) -> Result<Spoken, String> {
        let voice = self.voice.as_ref().ok_or("the voice is not read")?;
        voice.say(sentence, PrimeVoice::speaker(speaker)?)
    }
}

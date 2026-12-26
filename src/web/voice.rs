//! The voice, as the page's script fetches it and its worker holds it.

use wasm_bindgen::prelude::wasm_bindgen;

use crate::client::fetch::page as fetch;
use crate::client::voice::{Worker, thread};
use crate::common::clip::{Mark, Spoken};

/// Notes that the browser keeps the file published at `url`, answering
/// whether the voice reads it: one it does not is of an older voice.
#[wasm_bindgen]
pub fn voice_has(url: &str) -> bool {
    fetch::found(url)
}

/// Hears that `bytes` more of a file have come.
#[wasm_bindgen]
pub fn fetch_arrived(bytes: u32) {
    fetch::arrived(bytes);
}

/// Whether to keep what came from `url`, going by its SHA-256.
#[wasm_bindgen]
pub fn fetch_checked(url: &str, sha256: &str) -> bool {
    fetch::is_as_pinned(url, sha256)
}

/// Hears that the browser keeps what came from `url`.
#[wasm_bindgen]
pub fn fetch_kept(url: &str) {
    fetch::kept(url);
}

/// Hears why what is at `url` is not kept.
#[wasm_bindgen]
pub fn fetch_failed(url: &str, why: &str) {
    fetch::failed(url, why);
}

/// Hears whether the worker could read the voice.
#[wasm_bindgen]
pub fn voice_opened(would_read: bool) {
    thread::opened(would_read);
}

/// Hears the sentence asked for under `number`: its samples, the same sound
/// encoded, and its marks, each a byte of the sentence and the millisecond it
/// was reached at.
#[wasm_bindgen]
pub fn voice_spoke(number: u32, samples: Vec<i16>, encoded: Vec<u8>, marks: &[u32]) {
    let (marks, _) = marks.as_chunks();
    let marks = marks
        .iter()
        .map(|&[byte, millis]| Mark { byte, millis })
        .collect();
    let spoken = Spoken::kept(samples, Worker::RATE, encoded, marks);
    thread::spoke(number, Ok(spoken));
}

/// Hears why the sentence asked for under `number` was not said.
#[wasm_bindgen]
pub fn voice_refused(number: u32, why: String) {
    thread::spoke(number, Err(why));
}

/// Hears that the worker is gone.
#[wasm_bindgen]
pub fn voice_ended() {
    thread::ended();
}

/// The voice in the page's worker.
#[wasm_bindgen]
#[derive(Default)]
#[expect(
    missing_debug_implementations,
    reason = "a model has nothing to show, and only a script holds this"
)]
pub struct WorkerVoice(Worker);

#[wasm_bindgen]
impl WorkerVoice {
    /// With nothing read yet.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the file the browser kept from `url`.
    ///
    /// # Errors
    ///
    /// It does not read.
    pub fn take(&mut self, url: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.0.take(url, bytes)
    }

    /// Reads the voice from what it took.
    ///
    /// # Errors
    ///
    /// Something is missing, or it is not a voice.
    pub fn open(&mut self) -> Result<(), String> {
        self.0.open()
    }

    /// Says `sentence` as `speaker`.
    ///
    /// # Errors
    ///
    /// It could not.
    pub fn say(&self, speaker: &str, sentence: &str) -> Result<Said, String> {
        self.0.say(speaker, sentence).map(Said)
    }
}

/// One sentence said, in parts a worker can send.
#[wasm_bindgen]
#[derive(Debug)]
pub struct Said(Spoken);

#[wasm_bindgen]
impl Said {
    /// The sound.
    pub fn samples(&self) -> Vec<i16> {
        self.0.samples().to_vec()
    }

    /// The same, encoded.
    pub fn encoded(&self) -> Vec<u8> {
        self.0.encoded().to_vec()
    }

    /// Where the voice was, as [`voice_spoke`] takes it.
    pub fn marks(&self) -> Vec<u32> {
        let marks = self.0.marks().iter();
        marks.flat_map(|mark| [mark.byte, mark.millis]).collect()
    }
}

//! The voice, as the page's script fetches it and its worker holds it.

use wasm_bindgen::prelude::wasm_bindgen;

use crate::client::fetch::run as fetch;
use crate::client::voice::{Worker, thread};
use crate::common::clip::{Spoken, opus};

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

/// Hears the sentence asked for under `number`, encoded as a clip is kept.
#[wasm_bindgen]
pub fn voice_spoke(number: u32, clip: Vec<u8>) {
    let spoken = opus::decode(clip).ok_or_else(|| "its clip does not read".to_owned());
    thread::spoke(number, spoken);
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

    /// `sentence` as `speaker` says it, encoded as a clip is kept.
    ///
    /// # Errors
    ///
    /// It could not.
    pub fn say(&self, speaker: &str, sentence: &str) -> Result<Vec<u8>, String> {
        self.0.say(speaker, sentence).map(Spoken::into_encoded)
    }
}

//! Qwen3 ported to burn, where the device a model is loaded onto is the
//! backend, so one model definition serves the GPU and the CPU.
//!
//! Two checkpoints of that family are read here, and they are the same
//! decoder: Qwen3-TTS, which reads a sentence and answers in codec tokens a
//! vocoder turns into sound, and a Qwen3 text model, which reads a sentence
//! of Chinese and answers in English. `Voice` is the first, `Translator` the
//! second, and everything between them — the decoder stack, its attention,
//! the rotary table, sampling, the tokenizer, and the loader — is shared.
//!
//! Kokoro and `PrimeTTS`, the voices that speak on the CPU, are models of
//! their own. What those two share, and Qwen3 does not use, is `frames`,
//! `layers`, `noise`, `stft`, `text` and `weights`.
//!
//! The module touches no platform: weights and configuration arrive as bytes,
//! and audio leaves as samples. Choosing a device, finding the files, and
//! reaching a speaker are the frontends' work.

mod attention;
mod code_predictor;
mod codec;
mod config;
mod decoder;
mod error;
#[cfg(test)]
mod fixture;
mod frames;
pub mod kokoro;
mod layers;
mod load;
mod noise;
mod padding;
pub mod primetts;
mod prompt;
mod rotary;
mod said;
mod sampling;
mod speech_tokenizer;
mod stft;
mod talker;
#[cfg(test)]
mod test_checkpoint;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
mod text;
mod tokenizer;
mod translator;
mod vocoder;
mod voice;
mod weights;

pub use config::{ModelConfig, SpeechTokenizerConfig};
pub use error::Error;
pub use kokoro::{Kokoro, KokoroFiles};
#[cfg(test)]
pub use load::unstopped;
pub use load::{KeepGoing, Narrowing, Qwen3Tts};
pub use primetts::{PrimeTts, PrimeTtsFiles};
pub use said::Said;
pub use sampling::Filters;
#[cfg(test)]
pub use sampling::Sampling;
pub use speech_tokenizer::SpeechTokenizer;
pub use translator::{TranslateOptions, Translator};
#[cfg(test)]
pub use voice::VoiceFiles;
pub use voice::{SpeechOptions, Voice, VoiceParts};

//! What the checkpoint-backed tests need.
//!
//! The library reads no files, so finding the checkpoint is the harness's
//! work and lives here rather than in either test.

use std::path::PathBuf;

use crate::tts::translator::{TextModel, TranslatorConfig};
use crate::tts::voice::VoiceFiles;
use crate::tts::{
    ModelConfig, Narrowing, Qwen3Tts, Sampling, SpeechOptions, SpeechTokenizer,
    SpeechTokenizerConfig, Voice,
};
use burn::prelude::*;
use safetensors::SafeTensors;

/// The voice and language every checkpoint-backed test reads in, so that
/// what one of them hears is what another does.
pub const SPEAKER: &str = "vivian";
pub const LANGUAGE: &str = "chinese";

/// What a test asks a voice for: that speaker, that language, nothing
/// sampled, and a cap of its own.
///
/// Greedy because a test comparing two runs needs the second to be the
/// first; how many frames is each test's, being what it is measuring.
#[must_use]
pub fn speaking(max_frames: usize) -> SpeechOptions {
    SpeechOptions {
        speaker: Some(SPEAKER.to_string()),
        language: Some(LANGUAGE.to_string()),
        sampling: Sampling {
            max_frames,
            ..Sampling::greedy()
        },
    }
}

/// The Qwen3 text checkpoints a translator may be loaded from, smallest
/// first, named by the directory `langdu fetch` writes each to.
pub const TRANSLATORS: [&str; 2] = ["qwen3-0.6b", "qwen3-1.7b"];

/// The fetched voice, which is the checkpoint most of these tests read.
const VOICE: &str = "qwen3-tts-0.6b";

/// Reads a file of the fetched 0.6B voice.
///
/// # Panics
///
/// Panics if the checkpoint has not been fetched, naming the command that
/// fetches it.
pub fn checkpoint(file: &str) -> Vec<u8> {
    model_file(VOICE, file)
}

/// Loads the 0.6B checkpoint into the model its own `config.json` describes.
///
/// # Panics
///
/// Panics if the checkpoint is unreadable or does not fill the model.
pub fn load() -> (ModelConfig, Qwen3Tts, Device) {
    let device = Device::flex();
    let config = ModelConfig::from_json_bytes(&checkpoint("config.json")).expect("readable config");
    let model = Qwen3Tts::load(
        &config,
        checkpoint("model.safetensors"),
        Narrowing::Kept,
        &crate::tts::unstopped(),
        &device,
    )
    .expect("the checkpoint fills the model");
    (config, model, device)
}

/// Loads the speech tokenizer beside the 0.6B checkpoint.
///
/// # Panics
///
/// Panics if the checkpoint is unreadable or does not fill the decoder.
pub fn load_speech_tokenizer() -> (SpeechTokenizerConfig, SpeechTokenizer, Device) {
    let device = Device::flex();
    let config =
        SpeechTokenizerConfig::from_json_bytes(&checkpoint("speech_tokenizer/config.json"))
            .expect("readable config");
    let model = SpeechTokenizer::load(
        &config,
        checkpoint("speech_tokenizer/model.safetensors"),
        &crate::tts::unstopped(),
        &device,
    )
    .expect("the checkpoint fills the decoder");
    (config, model, device)
}

/// Loads both checkpoints and the tokenizer into a voice.
///
/// # Panics
///
/// Panics if anything the voice is made of is unreadable or does not match.
pub fn load_voice() -> Voice {
    load_voice_on(&Device::flex(), Narrowing::Kept)
}

/// The same voice on whichever device a test measures against, its text
/// vocabulary loaded as `narrowing` says.
///
/// # Panics
///
/// Panics if anything the voice is made of is unreadable or does not match.
pub fn load_voice_on(device: &Device, narrowing: Narrowing) -> Voice {
    let files = VoiceFiles {
        model_config: &checkpoint("config.json"),
        model_weights: checkpoint("model.safetensors"),
        speech_config: &checkpoint("speech_tokenizer/config.json"),
        speech_weights: checkpoint("speech_tokenizer/model.safetensors"),
        tokenizer: &checkpoint("tokenizer.json"),
        narrowing,
    };

    Voice::load(files, device).expect("the checkpoints make a voice")
}

/// Where a fetched checkpoint's files are.
fn models(model: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("models")
        .join(model)
}

/// Reads a file of any fetched checkpoint.
///
/// # Panics
///
/// Panics if the checkpoint has not been fetched, naming the command that
/// fetches it.
pub fn model_file(model: &str, file: &str) -> Vec<u8> {
    let path = models(model).join(file);
    std::fs::read(&path)
        .unwrap_or_else(|error| panic!("{}: {error}; run langdu fetch", path.display()))
}

/// Whether a Qwen3 text checkpoint has been fetched.
#[must_use]
pub fn has_translator(model: &str) -> bool {
    models(model).join("config.json").is_file()
}

/// Every safetensors shard of a checkpoint, read as the loader asks for it —
/// which is what keeps the 1.7B's 3.4GB and 0.6GB from being held at once.
pub fn translator_shards(model: &str) -> impl Iterator<Item = Vec<u8>> {
    let dir = models(model);
    let mut shards: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|kind| kind == "safetensors"))
        .collect();
    shards.sort();

    shards.into_iter().map(|path| {
        std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    })
}

/// Loads a Qwen3 text checkpoint into the model its own `config.json`
/// describes.
///
/// # Panics
///
/// Panics if the checkpoint is unreadable or does not fill the model.
pub fn load_translator(model: &str) -> (TranslatorConfig, TextModel, Device) {
    let device = Device::flex();
    let config = TranslatorConfig::from_json_bytes(&model_file(model, "config.json"))
        .expect("readable config");
    let text = TextModel::load(
        &config,
        translator_shards(model),
        &crate::tts::unstopped(),
        &device,
    )
    .expect("the checkpoint fills the model");
    (config, text, device)
}

/// A frame-major grid of codec tokens, shaped `(groups, len / groups)`.
///
/// # Panics
///
/// Panics if a token does not fit the backend's integer type, or if the tokens
/// do not divide evenly into `groups`.
pub fn grid(tokens: &[u32], groups: usize, device: &Device) -> Tensor<2, Int> {
    assert_eq!(tokens.len() % groups, 0, "a ragged grid of codec tokens");
    let frames = tokens.len() / groups;

    row(tokens, device).reshape([groups, frames])
}

/// Brings a grid of codec tokens back from the device, in the width the
/// checkpoints and the fixtures both count tokens in.
///
/// # Panics
///
/// Panics if the tensor does not hold integers, or holds one that is negative.
pub fn read_tokens<const D: usize>(tokens: Tensor<D, Int>) -> Vec<u32> {
    tokens
        .into_data()
        .as_slice::<i32>()
        .expect("int data")
        .iter()
        .map(|token| u32::try_from(*token).expect("a token that fits"))
        .collect()
}

/// Writes `samples` under `target/` as a mono 16-bit WAV, and returns where.
///
/// A tolerance says two waveforms are close; it does not say either one is
/// speech. This is how a person checks that.
///
/// # Panics
///
/// Panics if the file cannot be written, or if the audio is longer than a WAV
/// header can describe.
pub fn write_wav(name: &str, samples: &[f32], sample_rate: u32) -> PathBuf {
    /// Bytes of header a `RIFF` size counts, being everything after it.
    const HEADER_BYTES: u32 = 36;
    /// Uncompressed samples, which is format one.
    const PCM: u16 = 1;
    const CHANNELS: u16 = 1;
    const BITS_PER_SAMPLE: u16 = 16;

    let block_align = CHANNELS * BITS_PER_SAMPLE / 8;
    let audio_bytes = u32::try_from(samples.len() * block_align as usize).expect("audio that fits");

    let mut wav = Vec::with_capacity(HEADER_BYTES as usize + 8 + audio_bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((HEADER_BYTES + audio_bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(PCM.to_le_bytes());
    wav.extend(CHANNELS.to_le_bytes());
    wav.extend(sample_rate.to_le_bytes());
    wav.extend((sample_rate * u32::from(block_align)).to_le_bytes());
    wav.extend(block_align.to_le_bytes());
    wav.extend(BITS_PER_SAMPLE.to_le_bytes());
    wav.extend(b"data");
    wav.extend(audio_bytes.to_le_bytes());
    for sample in samples {
        let amplitude = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        wav.extend(amplitude.to_le_bytes());
    }

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(name);
    std::fs::write(&path, wav).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    path
}

/// A row of token ids, shaped `(1, len)`.
///
/// # Panics
///
/// Panics if a token does not fit the backend's integer type.
pub fn row(tokens: &[u32], device: &Device) -> Tensor<2, Int> {
    let tokens: Vec<i32> = tokens
        .iter()
        .map(|token| i32::try_from(*token).expect("a token that fits"))
        .collect();
    Tensor::<1, Int>::from_ints(tokens.as_slice(), device).unsqueeze_dim(0)
}

/// A recorded tensor of `f32`.
pub fn floats(fixture: &SafeTensors, name: &str) -> Vec<f32> {
    let view = fixture.tensor(name).expect("a recorded tensor");
    let (chunks, _) = view.data().as_chunks::<4>();
    chunks
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect()
}

/// A recorded tensor as a port passes it on: a batch of one.
pub fn recorded<const D: usize>(fixture: &SafeTensors, name: &str, device: &Device) -> Tensor<D> {
    let view = fixture.tensor(name).expect("a recorded tensor");
    let mut shape = [1; D];
    shape[1..].copy_from_slice(view.shape());
    Tensor::<1>::from_floats(floats(fixture, name).as_slice(), device).reshape(shape)
}

/// A recorded tensor of 64-bit integers.
pub fn integers(fixture: &SafeTensors, name: &str) -> Vec<i64> {
    let view = fixture.tensor(name).expect("a recorded tensor");
    let (chunks, _) = view.data().as_chunks::<8>();
    chunks
        .iter()
        .map(|bytes| i64::from_le_bytes(*bytes))
        .collect()
}

/// The root mean square of the difference, over that of `expected`.
#[must_use]
pub fn apart(actual: &[f32], expected: &[f32], name: &str) -> f32 {
    assert_eq!(actual.len(), expected.len(), "{name} is the wrong size");
    let energy = |values: &mut dyn Iterator<Item = f32>| values.map(|value| value * value).sum();
    let between: f32 = energy(
        &mut actual
            .iter()
            .zip(expected)
            .map(|(left, right)| left - right),
    );
    let within: f32 = energy(&mut expected.iter().copied());
    (between / within).sqrt()
}

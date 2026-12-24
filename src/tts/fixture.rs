//! A voice small enough to build in memory.
//!
//! The real checkpoints are gigabytes and have to be fetched, so what they
//! can prove is gated behind a download. What is here is the shapes they
//! have, shrunk until a test can build one — a text embedding wider than the
//! stream, heads whose total width exceeds it, fewer key heads than query
//! heads — filled with noise rather than weights.
//! What comes out says nothing worth hearing; what it proves is everything
//! about a pass that does not need real weights.

use burn::prelude::*;

use crate::tts::config::{CodePredictorConfig, ModelConfig, SpeechTokenizerConfig, TalkerConfig};
use crate::tts::voice::{Voice, VoiceParts};

/// The talker's own `config.json`, as the checkpoint ships it.
const TALKER: &[u8] = include_bytes!("../../tests/fixtures/config-0b6.json");

/// A speech tokenizer's, shrunk to what a test can decode through.
const SPEECH: &[u8] = include_bytes!("../../tests/fixtures/config-tokenizer-small.json");

/// The vocabulary those two were shrunk beside.
pub const SMALL_TOKENIZER: &[u8] = include_bytes!("../../tests/fixtures/tokenizer-small.json");

/// Narrows a real talker to something a test can build in memory, keeping the
/// shape relationships that matter.
///
/// The vocabularies are left alone, because the control tokens the checkpoint
/// names live near the top of them. A test that needs them smaller says so
/// itself.
pub const fn shrink_talker(config: &mut TalkerConfig) {
    config.hidden_size = 8;
    config.text_hidden_size = 16;
    config.num_hidden_layers = 2;
    config.num_attention_heads = 4;
    config.num_key_value_heads = 2;
    config.head_dim = 4;
    config.intermediate_size = 16;
    shrink_code_predictor(&mut config.code_predictor);
}

/// The same, for the code predictor, whose stream is the talker's width.
pub const fn shrink_code_predictor(config: &mut CodePredictorConfig) {
    config.hidden_size = 8;
    config.num_hidden_layers = 2;
    config.num_attention_heads = 4;
    config.num_key_value_heads = 2;
    config.head_dim = 4;
    config.intermediate_size = 16;
}

/// The real checkpoints' shapes, shrunk, with the two halves agreeing on a
/// frame's four groups.
///
/// # Panics
///
/// Panics if the committed configuration will not parse, which would be this
/// module's own fixture having gone missing.
#[must_use]
pub fn small_config() -> ModelConfig {
    let mut config = ModelConfig::from_json_bytes(TALKER).expect("the committed configuration");
    shrink_talker(&mut config.talker);

    let talker = &mut config.talker;
    talker.num_code_groups = 4;
    talker.max_position_embeddings = 64;
    // These weights are noise, so the token that ends an utterance is as
    // likely as any other; counting frames needs it out of reach.
    talker.codec_eos_token_id = talker.vocab_size as u32;
    talker.code_predictor.num_code_groups = 4;

    config
}

/// The speech tokenizer beside it.
///
/// # Panics
///
/// Panics if the committed configuration will not parse.
#[must_use]
pub fn small_speech_config() -> SpeechTokenizerConfig {
    SpeechTokenizerConfig::from_json_bytes(SPEECH).expect("the committed configuration")
}

/// All three as a voice, on whichever device the caller is testing.
///
/// # Panics
///
/// Panics if the committed fixtures will not parse, or do not agree with each
/// other.
#[must_use]
pub fn small_voice(device: &Device) -> Voice {
    let config = small_config();
    let speech_config = small_speech_config();

    Voice::assemble(
        VoiceParts {
            model: config.init(device),
            speech: speech_config.init(device),
            config,
            speech_config,
        },
        SMALL_TOKENIZER,
        device,
    )
    .expect("the committed fixtures make a voice")
}

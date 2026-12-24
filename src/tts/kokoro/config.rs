//! What Kokoro's `config.json` states that its weights do not: how many
//! times a layer is repeated, and by how much a convolution strides or
//! dilates. Every width is read off the tensors.

use serde::Deserialize;

use crate::tts::Error;
use crate::tts::stft::IstftConfig;

/// The `config.json` of a Kokoro-82M checkpoint.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct KokoroConfig {
    /// Convolutions in the text encoder, and LSTMs in the duration encoder.
    pub(super) n_layer: usize,
    /// The width of each half of a style: what steers the decoder, and
    /// what steers the prosody.
    pub(super) style_dim: usize,
    /// The phoneme-level BERT.
    #[serde(rename = "plbert")]
    pub(super) albert: AlbertConfig,
    /// The vocoder.
    #[serde(rename = "istftnet")]
    pub(super) vocoder: IstftConfig,
}

/// The ALBERT that reads the phonemes, one layer applied over and over.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct AlbertConfig {
    /// Heads the hidden width is split between.
    pub(super) num_attention_heads: usize,
    /// Times the shared layer is applied.
    pub(super) num_hidden_layers: usize,
}

impl KokoroConfig {
    /// Parses a `config.json`.
    pub(super) fn parse(config: &[u8]) -> Result<Self, Error> {
        serde_json::from_slice(config).map_err(Error::Config)
    }
}

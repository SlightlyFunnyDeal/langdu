//! What `PrimeTTS`'s `config.json` states that its weights do not: how many
//! heads attend, how many sub-bands are spoken, and by how much a
//! convolution strides or dilates. Every width is read off the tensors.

use serde::Deserialize;

use super::PrimeTts;
use crate::tts::Error;
use crate::tts::stft::IstftConfig;

/// The `config.json` of a `PrimeTTS` v2.1 checkpoint.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct PrimeConfig {
    data: DataConfig,
    pub(super) model: NetworkConfig,
}

#[derive(Debug, Clone, Deserialize)]
struct DataConfig {
    sampling_rate: u32,
}

/// The network: what of its shape the tensors do not say.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct NetworkConfig {
    /// Heads the encoder's width is split between.
    pub(super) n_heads: usize,
    /// Layers of the encoder.
    pub(super) n_layers: usize,
    /// Bands the decoder speaks in, each at a fraction of the rate.
    pub(super) subbands: usize,
    /// What each band is spoken by.
    #[serde(flatten)]
    pub(super) vocoder: IstftConfig,
}

impl PrimeConfig {
    /// Parses a `config.json`, which has to be of a voice at the rate this
    /// one is spoken at.
    pub(super) fn parse(config: &[u8]) -> Result<Self, Error> {
        let parsed: Self = serde_json::from_slice(config).map_err(Error::Config)?;
        let rate = parsed.data.sampling_rate;
        if rate != PrimeTts::SAMPLE_RATE {
            return Err(Error::Inconsistent(format!(
                "a voice at {rate} Hz, where {} is what is spoken",
                PrimeTts::SAMPLE_RATE
            )));
        }
        if parsed.model.n_heads == 0 || parsed.model.subbands == 0 || parsed.model.vocoder.hop == 0
        {
            return Err(Error::Inconsistent(
                "no heads, no sub-bands or no hop".to_owned(),
            ));
        }
        Ok(parsed)
    }
}

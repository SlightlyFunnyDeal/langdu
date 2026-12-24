//! The architecture a Qwen3 text checkpoint's `config.json` states.
//!
//! Nothing is defaulted, for the reason [`crate::tts::ModelConfig`] defaults
//! nothing: the 0.6B and 1.7B checkpoints differ in `hidden_size` and
//! `intermediate_size` alone, so a defaulted dimension builds a model of the
//! wrong shape against weights that are the right one.

use serde::Deserialize;

use crate::tts::Error;
use crate::tts::attention::AttentionConfig;
use crate::tts::decoder::{DecoderConfig, StackConfig};

/// The `config.json` of a `Qwen3-*B` text checkpoint.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(serde::Serialize))]
pub struct TranslatorConfig {
    /// Width of the decoder's residual stream.
    pub hidden_size: usize,
    /// Number of decoder blocks.
    pub num_hidden_layers: usize,
    /// Query heads.
    pub num_attention_heads: usize,
    /// Key and value heads, fewer than the query heads under GQA.
    pub num_key_value_heads: usize,
    /// Width of one attention head, independent of `hidden_size`.
    pub head_dim: usize,
    /// Width of the MLP's hidden layer.
    pub intermediate_size: usize,
    /// The vocabulary the model both embeds and predicts over.
    pub vocab_size: usize,
    /// Epsilon of every RMS norm.
    pub rms_norm_eps: f64,
    /// Base frequency of the rotary embedding.
    pub rope_theta: f64,
    /// Longest position the checkpoint was trained to address.
    pub max_position_embeddings: usize,
    /// How far back a query may attend, where the checkpoint windows at all.
    pub sliding_window: Option<usize>,
    /// Whether the window is used. Qwen3 states a window and turns it off,
    /// so the two are read together rather than the window alone.
    pub use_sliding_window: bool,
    /// Whether the head reads the embedding's own rows rather than a matrix
    /// of its own. Both are stated in these checkpoints, and this is what
    /// says which the model was trained with.
    pub tie_word_embeddings: bool,
    /// The token the model draws to end its turn.
    pub eos_token_id: u32,
}

impl TranslatorConfig {
    /// Parses a checkpoint's `config.json`.
    ///
    /// # Errors
    ///
    /// The bytes are not JSON, or state no value for a field the model's
    /// shape depends on.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let config: Self = serde_json::from_slice(bytes).map_err(Error::Config)?;

        if !config
            .num_attention_heads
            .is_multiple_of(config.num_key_value_heads)
        {
            return Err(Error::Inconsistent(format!(
                "{} query heads do not divide into {} key-value groups",
                config.num_attention_heads, config.num_key_value_heads
            )));
        }
        // A window of none forbids every pair, and softmax over a wholly
        // forbidden row is `NaN` rather than an error.
        if config.window() == Some(0) {
            return Err(Error::Inconsistent(
                "an attention window of no positions leaves a query nothing to attend, \
                 not even itself"
                    .to_string(),
            ));
        }

        Ok(config)
    }

    /// How far back a query may attend, or `None` for the whole past.
    #[must_use]
    pub const fn window(&self) -> Option<usize> {
        if self.use_sliding_window {
            self.sliding_window
        } else {
            None
        }
    }

    /// The shape of the decoder stack.
    #[must_use]
    pub const fn stack(&self) -> StackConfig {
        StackConfig {
            block: DecoderConfig {
                attention: AttentionConfig {
                    hidden_size: self.hidden_size,
                    num_heads: self.num_attention_heads,
                    num_key_value_heads: self.num_key_value_heads,
                    head_dim: self.head_dim,
                    rms_norm_eps: self.rms_norm_eps,
                    qk_norm: true,
                },
                intermediate_size: self.intermediate_size,
                layer_scale: false,
            },
            num_layers: self.num_hidden_layers,
            rope_theta: self.rope_theta,
            sliding_window: self.window(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG_0B6: &[u8] = include_bytes!("../../../tests/fixtures/config-qwen3-0b6.json");
    const CONFIG_1B7: &[u8] = include_bytes!("../../../tests/fixtures/config-qwen3-1b7.json");

    #[test]
    fn parses_the_shape_of_the_0b6_checkpoint() {
        let config = TranslatorConfig::from_json_bytes(CONFIG_0B6).expect("valid config");

        assert_eq!(config.hidden_size, 1024);
        assert_eq!(config.num_hidden_layers, 28);
        assert_eq!(config.num_attention_heads, 16);
        assert_eq!(config.num_key_value_heads, 8);
        assert_eq!(config.head_dim, 128);
        assert_eq!(config.intermediate_size, 3072);
        assert_eq!(config.vocab_size, 151_936);
        assert!(config.tie_word_embeddings);
    }

    /// The two sizes differ in the stream and the MLP alone, which is what
    /// lets one model definition serve both.
    #[test]
    fn the_larger_checkpoint_differs_only_in_its_widths() {
        let small = TranslatorConfig::from_json_bytes(CONFIG_0B6).expect("valid config");
        let large = TranslatorConfig::from_json_bytes(CONFIG_1B7).expect("valid config");

        assert_eq!(large.hidden_size, 2048);
        assert_eq!(large.intermediate_size, 6144);
        assert_eq!(large.num_hidden_layers, small.num_hidden_layers);
        assert_eq!(large.num_attention_heads, small.num_attention_heads);
        assert_eq!(large.num_key_value_heads, small.num_key_value_heads);
        assert_eq!(large.head_dim, small.head_dim);
        assert_eq!(large.vocab_size, small.vocab_size);
    }

    /// The checkpoint states a window and turns it off; reading the window
    /// alone would attend a fraction of the sentence.
    #[test]
    fn a_window_that_is_not_used_is_no_window() {
        let config = TranslatorConfig::from_json_bytes(CONFIG_0B6).expect("valid config");

        assert_eq!(config.window(), None);
        assert_eq!(config.stack().sliding_window, None);
    }

    #[test]
    fn a_window_of_no_positions_is_refused() {
        let stated = String::from_utf8(CONFIG_0B6.to_vec())
            .expect("utf-8 fixture")
            .replace("\"sliding_window\": null", "\"sliding_window\": 0")
            .replace(
                "\"use_sliding_window\": false",
                "\"use_sliding_window\": true",
            );

        let error = TranslatorConfig::from_json_bytes(stated.as_bytes()).expect_err("no window");

        assert!(matches!(error, Error::Inconsistent(_)), "{error}");
    }

    #[test]
    fn a_config_missing_a_dimension_is_refused() {
        let error = TranslatorConfig::from_json_bytes(b"{}").expect_err("no dimensions");

        assert!(matches!(error, Error::Config(_)), "{error}");
    }
}

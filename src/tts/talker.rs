//! The talker: a Qwen3 decoder that predicts codec tokens from text.
//!
//! Two channels share every position. The text channel carries the sentence
//! being read, the codec channel carries what has been spoken, and their
//! embeddings are summed before the stack sees them. Assembling that pair is
//! the caller's work; the talker embeds each channel and runs the stack.

use burn::nn::{Embedding, EmbeddingConfig, Linear, LinearConfig, RmsNorm, RmsNormConfig};
use burn::prelude::*;
use burn::tensor::FloatDType;
use burn::tensor::activation::silu;

use crate::tts::attention::AttentionConfig;
use crate::tts::config::TalkerConfig;
use crate::tts::decoder::{DecoderConfig, DecoderStack, StackConfig, StackState};

impl TalkerConfig {
    /// The shape of the talker's decoder stack.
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
            sliding_window: None,
        }
    }

    /// Builds the talker with uninitialised weights, for a loader to fill.
    #[must_use]
    pub fn init(&self, device: &Device) -> Talker {
        Talker {
            text_embedding: EmbeddingConfig::new(self.text_vocab_size, self.text_hidden_size)
                .init(device),
            text_projection_in: LinearConfig::new(self.text_hidden_size, self.text_hidden_size)
                .init(device),
            text_projection_out: LinearConfig::new(self.text_hidden_size, self.hidden_size)
                .init(device),
            codec_embedding: EmbeddingConfig::new(self.vocab_size, self.hidden_size).init(device),
            stack: self.stack().init(device),
            output_norm: RmsNormConfig::new(self.hidden_size)
                .with_epsilon(self.rms_norm_eps)
                .init(device),
            codec_head: LinearConfig::new(self.hidden_size, self.vocab_size)
                .with_bias(false)
                .init(device),
        }
    }
}

/// The talker language model.
#[derive(Module, Debug)]
pub struct Talker {
    text_embedding: Embedding,
    text_projection_in: Linear,
    text_projection_out: Linear,
    codec_embedding: Embedding,
    stack: DecoderStack,
    output_norm: RmsNorm,
    codec_head: Linear,
}

impl Talker {
    /// Embeds text tokens, shaped `(batch, seq)`, into the stack's width.
    ///
    /// The text vocabulary is embedded wider than the stream and projected
    /// down, so this is not interchangeable with [`Self::embed_codec`].
    #[must_use]
    pub fn embed_text(&self, tokens: Tensor<2, Int>) -> Tensor<3> {
        let embedded = self.text_embedding.forward(tokens).cast(FloatDType::F32);
        let projected = silu(self.text_projection_in.forward(embedded));
        self.text_projection_out.forward(projected)
    }

    /// Embeds codec tokens, shaped `(batch, seq)`, into the stack's width.
    #[must_use]
    pub fn embed_codec(&self, tokens: Tensor<2, Int>) -> Tensor<3> {
        self.codec_embedding.forward(tokens)
    }

    /// Runs summed embeddings through the stack, returning normalised hidden
    /// states — what both the codec head and the code predictor read.
    #[must_use]
    pub fn forward(&self, embeddings: Tensor<3>, state: &mut StackState) -> Tensor<3> {
        self.output_norm
            .forward(self.stack.forward(embeddings, state))
    }

    /// Scores every codec token at every position.
    #[must_use]
    pub fn logits(&self, hidden: Tensor<3>) -> Tensor<3> {
        self.codec_head.forward(hidden)
    }

    /// Blocks in the talker's stack.
    #[must_use]
    #[cfg(test)]
    pub const fn depth(&self) -> usize {
        self.stack.depth()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::config::ModelConfig;
    use crate::tts::fixture::shrink_talker;
    use crate::tts::test_support::assert_close;

    const CONFIG_0B6: &[u8] = include_bytes!("../../tests/fixtures/config-0b6.json");

    /// Shrunk further than the shared narrowing: these tests index nothing
    /// but low tokens, so the vocabularies come down too.
    fn small() -> TalkerConfig {
        let mut config = ModelConfig::from_json_bytes(CONFIG_0B6)
            .expect("valid config")
            .talker;
        shrink_talker(&mut config);
        config.vocab_size = 32;
        config.text_vocab_size = 64;
        config.max_position_embeddings = 16;
        config
    }

    #[test]
    fn both_channels_embed_into_the_streams_width() {
        let device = Device::flex();
        let config = small();
        let talker = config.init(&device);
        let tokens = Tensor::<2, Int>::from_ints([[1, 2, 3]], &device);

        let text = talker.embed_text(tokens.clone());
        let codec = talker.embed_codec(tokens);

        assert_eq!(text.dims(), [1, 3, config.hidden_size]);
        assert_eq!(codec.dims(), [1, 3, config.hidden_size]);
    }

    #[test]
    fn the_stack_scores_every_codec_token() {
        let device = Device::flex();
        let config = small();
        let talker = config.init(&device);
        let mut state = config
            .stack()
            .state(config.max_position_embeddings, &device);
        let tokens = Tensor::<2, Int>::from_ints([[1, 2, 3]], &device);

        let hidden = talker.forward(talker.embed_codec(tokens), &mut state);
        let logits = talker.logits(hidden.clone());

        assert_eq!(hidden.dims(), [1, 3, config.hidden_size]);
        assert_eq!(logits.dims(), [1, 3, config.vocab_size]);
        assert_eq!(state.len(), 3);
    }

    /// Prefilling a prompt then stepping must land where prefilling the whole
    /// sequence lands, or generation drifts away from the prompt it continues.
    #[test]
    fn stepping_after_a_prefill_matches_prefilling_the_lot() {
        let device = Device::flex();
        let config = small();
        let talker = config.init(&device);
        let tokens = Tensor::<2, Int>::from_ints([[5, 6, 7, 8]], &device);
        let embeddings = talker.embed_codec(tokens);

        let mut whole = config
            .stack()
            .state(config.max_position_embeddings, &device);
        let expected = talker.forward(embeddings.clone(), &mut whole);

        let mut split = config
            .stack()
            .state(config.max_position_embeddings, &device);
        let prefilled = talker.forward(embeddings.clone().narrow(1, 0, 3), &mut split);
        let stepped = talker.forward(embeddings.narrow(1, 3, 1), &mut split);

        assert_eq!(split.len(), 4);
        assert_close(Tensor::cat(vec![prefilled, stepped], 1), expected, 1e-5);
    }

    #[test]
    fn a_cleared_state_starts_over() {
        let device = Device::flex();
        let config = small();
        let talker = config.init(&device);
        let mut state = config
            .stack()
            .state(config.max_position_embeddings, &device);
        let tokens = Tensor::<2, Int>::from_ints([[5, 6]], &device);
        let embeddings = talker.embed_codec(tokens);

        let first = talker.forward(embeddings.clone(), &mut state);
        state.clear();
        assert!(state.is_empty());
        let second = talker.forward(embeddings, &mut state);

        assert_close(second, first, 1e-6);
    }
}

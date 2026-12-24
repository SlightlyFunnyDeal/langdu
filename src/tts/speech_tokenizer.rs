//! The speech tokenizer's decoder: codec tokens in, a waveform out.
//!
//! Four steps. The codebooks turn each frame's tokens back into a continuous
//! vector; a convolution widens the result; a small transformer smooths it
//! along time; and the vocoder expands it into samples. The transformer is the
//! decoder stack the talker uses, configured the way this checkpoint trained
//! it: no query and key norms, a scale on each branch, and attention over a
//! sliding window rather than the whole utterance.

use burn::nn::conv::Conv1d;
use burn::nn::{Linear, LinearConfig, RmsNorm, RmsNormConfig};
use burn::prelude::*;

use crate::tts::attention::AttentionConfig;
use crate::tts::codec::RvqDequantizer;
use crate::tts::config::{SpeechTokenizerConfig, VocoderConfig};
use crate::tts::decoder::{DecoderConfig, DecoderStack, StackConfig};
use crate::tts::vocoder::{Vocoder, causal_conv};

/// Kernel of the convolution widening dequantized frames to the stream the
/// transformer and vocoder share.
const INPUT_KERNEL: usize = 3;

impl VocoderConfig {
    /// The shape of the pre-transformer's stack.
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
                    qk_norm: false,
                },
                intermediate_size: self.intermediate_size,
                layer_scale: true,
            },
            num_layers: self.num_hidden_layers,
            rope_theta: self.rope_theta,
            sliding_window: Some(self.sliding_window),
        }
    }

    fn pre_transformer(&self, device: &Device) -> PreTransformer {
        PreTransformer {
            input_projection: LinearConfig::new(self.latent_dim, self.hidden_size).init(device),
            stack: self.stack().init(device),
            norm: RmsNormConfig::new(self.hidden_size)
                .with_epsilon(self.rms_norm_eps)
                .init(device),
            output_projection: LinearConfig::new(self.hidden_size, self.latent_dim).init(device),
        }
    }
}

/// The transformer between the codebooks and the vocoder, which smooths a
/// frame against the ones around it before any of them becomes sound.
#[derive(Module, Debug)]
struct PreTransformer {
    input_projection: Linear,
    stack: DecoderStack,
    norm: RmsNorm,
    output_projection: Linear,
}

impl PreTransformer {
    /// Refines `x`, shaped `(1, latent, frames)`, keeping its shape.
    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let along_time = self.input_projection.forward(x.swap_dims(1, 2));
        let frames = along_time.dims()[1];
        // The stack only ever prefills, so it need reach no further than the
        // frames in hand.
        let mut state = self.stack.config().state(frames, &along_time.device());

        let refined = self.stack.forward(along_time, &mut state);
        self.output_projection
            .forward(self.norm.forward(refined))
            .swap_dims(1, 2)
    }
}

/// The decoder half of a `Qwen3-TTS-Tokenizer-12Hz` checkpoint.
///
/// The encoder half, which turns recorded audio into tokens, is not here:
/// reading a voice is what cloning one needs, and speaking is what this module
/// does.
#[derive(Module, Debug)]
pub struct SpeechTokenizer {
    dequantizer: RvqDequantizer,
    input: Conv1d,
    pre_transformer: PreTransformer,
    vocoder: Vocoder,
}

impl SpeechTokenizerConfig {
    /// Builds the decoder with uninitialised weights, for
    /// [`SpeechTokenizer::load`] to fill.
    #[must_use]
    pub fn init(&self, device: &Device) -> SpeechTokenizer {
        let decoder = &self.decoder;

        SpeechTokenizer {
            dequantizer: self.dequantizer(device),
            input: causal_conv(decoder.quantizer_dim, decoder.latent_dim, INPUT_KERNEL, 1)
                .init(device),
            pre_transformer: decoder.pre_transformer(device),
            vocoder: decoder.vocoder(device),
        }
    }
}

impl SpeechTokenizer {
    /// Decodes `tokens`, shaped `(codebooks, frames)`, into the samples they
    /// voice.
    ///
    /// The samples stay on the device. Reading them back is the caller's.
    ///
    /// # Panics
    ///
    /// Panics if `tokens` holds a different number of codebooks than the
    /// checkpoint's quantizer does.
    #[must_use]
    pub fn decode(&self, tokens: Tensor<2, Int>) -> Tensor<1> {
        let frames = self.dequantizer.dequantize(tokens);
        let latents = self.input.forward(frames);

        self.vocoder.forward(self.pre_transformer.forward(latents))
    }
}

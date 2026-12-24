//! The residual codebooks, and the lookup that turns codec tokens back into
//! the continuous frames the vocoder expands.
//!
//! Each codebook is stored the way the encoder trained it, as a running sum
//! per entry and a count of how often that entry was chosen; the entry itself
//! is their quotient. Dividing the rows a frame names, rather than the whole
//! table, keeps the work proportional to the audio instead of to the
//! vocabulary.

use burn::module::Param;
use burn::nn::conv::{Conv1d, Conv1dConfig};
use burn::prelude::*;

use crate::tts::config::SpeechTokenizerConfig;

/// Floor on a codebook entry's usage count, below which its quotient would
/// divide by zero. An entry chosen this rarely contributes nothing anyway.
const MIN_CLUSTER_USAGE: f32 = 1e-7;

impl SpeechTokenizerConfig {
    /// Builds the dequantizer with uninitialised weights, for a loader to
    /// fill.
    ///
    /// # Panics
    ///
    /// Panics if the semantic codebooks do not leave at least one residual
    /// codebook behind them, which no checkpoint this module loads does.
    #[must_use]
    pub fn dequantizer(&self, device: &Device) -> RvqDequantizer {
        let semantic = self.decoder.num_semantic_quantizers;
        let total = self.decoder.num_quantizers;
        assert!(
            semantic < total,
            "{semantic} semantic codebooks leave none of {total} for the residual detail"
        );

        RvqDequantizer {
            semantic: self.group(semantic, device),
            residual: self.group(total - semantic, device),
        }
    }

    fn group(&self, codebooks: usize, device: &Device) -> RvqGroup {
        let entries = self.decoder.codebook_size;
        let width = self.encoder.codebook_dim;

        RvqGroup {
            codebooks: (0..codebooks)
                .map(|_| Codebook {
                    embedding_sum: Param::from_tensor(Tensor::zeros([entries, width], device)),
                    cluster_usage: Param::from_tensor(Tensor::ones([entries], device)),
                })
                .collect(),
            output: Conv1dConfig::new(width, self.decoder.quantizer_dim, 1)
                .with_bias(false)
                .init(device),
        }
    }
}

/// One codebook, held as the encoder trained it.
#[derive(Module, Debug)]
struct Codebook {
    embedding_sum: Param<Tensor<2>>,
    cluster_usage: Param<Tensor<1>>,
}

impl Codebook {
    /// The entries `tokens` names, shaped `(frames, width)`.
    fn lookup(&self, tokens: Tensor<1, Int>) -> Tensor<2> {
        let sums = self.embedding_sum.val().select(0, tokens.clone());
        let usage = self
            .cluster_usage
            .val()
            .select(0, tokens)
            .clamp_min(MIN_CLUSTER_USAGE);

        sums.div(usage.unsqueeze_dim(1))
    }
}

/// Codebooks quantized together, and the projection widening their sum.
#[derive(Module, Debug)]
struct RvqGroup {
    codebooks: Vec<Codebook>,
    output: Conv1d,
}

impl RvqGroup {
    /// Sums what every codebook contributes to each frame of `tokens`, shaped
    /// `(codebooks, frames)`, and widens the result to `(1, quantizer, frames)`.
    fn dequantize(&self, tokens: Tensor<2, Int>) -> Tensor<3> {
        let summed = self
            .codebooks
            .iter()
            .zip(tokens.iter_dim(0))
            .map(|(codebook, row)| codebook.lookup(row.squeeze_dim(0)))
            .reduce(Tensor::add)
            .expect("a group holds at least one codebook");

        self.output.forward(summed.transpose().unsqueeze())
    }
}

/// The residual codebooks a frame's tokens index into.
#[derive(Module, Debug)]
pub struct RvqDequantizer {
    semantic: RvqGroup,
    residual: RvqGroup,
}

impl RvqDequantizer {
    /// Turns `tokens`, shaped `(codebooks, frames)`, into the frames they
    /// stand for, shaped `(1, quantizer, frames)`.
    ///
    /// # Panics
    ///
    /// Panics if `tokens` holds a different number of codebooks than the
    /// dequantizer does.
    #[must_use]
    pub fn dequantize(&self, tokens: Tensor<2, Int>) -> Tensor<3> {
        let semantic = self.semantic.codebooks.len();
        let residual = self.residual.codebooks.len();
        let [given, _] = tokens.dims();
        assert_eq!(
            given,
            semantic + residual,
            "a frame of {given} codebooks cannot be read by {} codebooks",
            semantic + residual
        );

        let detail = tokens.clone().narrow(0, semantic, residual);
        self.semantic
            .dequantize(tokens.narrow(0, 0, semantic))
            .add(self.residual.dequantize(detail))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::test_support::assert_close;

    /// The real checkpoint's shape, narrowed to a size a test can read: three
    /// codebooks of four two-wide entries, widened to three.
    fn config() -> SpeechTokenizerConfig {
        let mut config = SpeechTokenizerConfig::from_json_bytes(include_bytes!(
            "../../tests/fixtures/config-tokenizer.json"
        ))
        .expect("valid config");

        config.encoder.codebook_dim = 2;
        config.decoder.codebook_size = 4;
        config.decoder.quantizer_dim = 3;
        config.decoder.num_quantizers = 3;
        config.decoder.num_semantic_quantizers = 1;
        config
    }

    /// An entry is its running sum over its usage count, so a sum of `[2, 4]`
    /// used twice is the entry `[1, 2]`.
    #[test]
    fn an_entry_is_its_sum_over_its_usage() {
        let device = Device::flex();
        let codebook = Codebook {
            embedding_sum: Param::from_tensor(Tensor::from_floats(
                [[2.0, 4.0], [9.0, 3.0], [0.0, 0.0], [1.0, 1.0]],
                &device,
            )),
            cluster_usage: Param::from_tensor(Tensor::from_floats([2.0, 3.0, 1.0, 4.0], &device)),
        };

        let looked_up = codebook.lookup(Tensor::from_ints([0, 1], &device));

        assert_close(
            looked_up,
            Tensor::from_floats([[1.0, 2.0], [3.0, 1.0]], &device),
            1e-6,
        );
    }

    /// An entry no frame ever chose divides by its floor rather than by zero.
    #[test]
    fn an_unused_entry_does_not_divide_by_zero() {
        let device = Device::flex();
        let codebook = Codebook {
            embedding_sum: Param::from_tensor(Tensor::zeros([2, 2], &device)),
            cluster_usage: Param::from_tensor(Tensor::zeros([2], &device)),
        };

        let looked_up = codebook.lookup(Tensor::from_ints([0], &device));

        assert!(looked_up.into_data().as_slice::<f32>().expect("f32 data")[0].is_finite());
    }

    #[test]
    fn a_frame_dequantizes_to_the_quantizers_width() {
        let device = Device::flex();
        let dequantizer = config().dequantizer(&device);
        let tokens = Tensor::<2, Int>::from_ints([[0, 1], [2, 3], [1, 0]], &device);

        let frames = dequantizer.dequantize(tokens);

        assert_eq!(frames.dims(), [1, 3, 2]);
    }

    #[test]
    #[should_panic(expected = "cannot be read by")]
    fn a_frame_of_the_wrong_width_is_refused() {
        let device = Device::flex();
        let dequantizer = config().dequantizer(&device);

        let _ = dequantizer.dequantize(Tensor::from_ints([[0, 1]], &device));
    }

    /// Every codebook contributes to every frame, so silencing the residual
    /// ones has to change the result.
    #[test]
    fn each_codebook_contributes_to_the_frame() {
        let device = Device::flex();
        let mut dequantizer = config().dequantizer(&device);
        for codebook in &mut dequantizer.residual.codebooks {
            codebook.embedding_sum =
                Param::from_tensor(Tensor::from_floats([[1.0, -1.0]; 4], &device));
        }
        let tokens = Tensor::<2, Int>::from_ints([[0, 1], [2, 3], [1, 0]], &device);

        let whole = dequantizer.dequantize(tokens.clone());
        for codebook in &mut dequantizer.residual.codebooks {
            codebook.embedding_sum = Param::from_tensor(Tensor::zeros([4, 2], &device));
        }
        let semantic_only = dequantizer.dequantize(tokens);

        let difference = whole.sub(semantic_only).abs().max().into_scalar::<f32>();
        assert!(difference > 1e-3, "the residual codebooks changed nothing");
    }
}

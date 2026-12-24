//! How long each phoneme lasts: the predictor's own encoder of the BERT's
//! reading, and the frames it gives each phoneme.

use burn::prelude::*;
use burn::tensor::activation::sigmoid;

use super::adain::AdaLayerNorm;
use crate::tts::Error;
use crate::tts::layers::{BiLstm, Linear};
use crate::tts::weights::Weights;

const PREFIX: &str = "predictor.module";

/// The predictor's encoder, which keeps the style beside every phoneme.
#[derive(Debug)]
pub(super) struct DurationEncoder {
    layers: Vec<(BiLstm, AdaLayerNorm)>,
}

impl DurationEncoder {
    pub(super) fn read(weights: &mut Weights<'_>, depth: usize) -> Result<Self, Error> {
        let layers = (0..depth)
            .map(|at| {
                let named = |index: usize| format!("{PREFIX}.text_encoder.lstms.{index}");
                let lstm = BiLstm::read(weights, &named(2 * at))?;
                Ok((lstm, AdaLayerNorm::read(weights, &named(2 * at + 1))?))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self { layers })
    }

    /// `[1, phonemes, width]` to the same with the style's width beside it.
    pub(super) fn forward(&self, phonemes: Tensor<3>, style: &Tensor<2>) -> Tensor<3> {
        let mut x = styled(phonemes, style);
        for (lstm, norm) in &self.layers {
            x = styled(norm.forward(lstm.forward(x), style.clone()), style);
        }
        x
    }
}

/// `x` with the style beside every step.
fn styled(x: Tensor<3>, style: &Tensor<2>) -> Tensor<3> {
    let [_, length, _] = x.dims();
    let beside = style.clone().unsqueeze_dim::<3>(1).repeat_dim(1, length);
    Tensor::cat(vec![x, beside], 2)
}

/// The frames each phoneme is given.
#[derive(Debug)]
pub(super) struct Durations {
    lstm: BiLstm,
    /// One logit per frame a phoneme may last, the frames it does last
    /// being how many of them come out on.
    projection: Linear,
}

impl Durations {
    pub(super) fn read(weights: &mut Weights<'_>) -> Result<Self, Error> {
        Ok(Self {
            lstm: BiLstm::read(weights, &format!("{PREFIX}.lstm"))?,
            projection: Linear::read(weights, &format!("{PREFIX}.duration_proj.linear_layer"))?,
        })
    }

    /// Frames per phoneme from the encoder's output, said at `pace`.
    pub(super) fn of(&self, encoded: Tensor<3>, pace: f32) -> Vec<usize> {
        let lasting = sigmoid(self.projection.forward(self.lstm.forward(encoded))).sum_dim(2);
        lasting
            .into_data()
            .as_slice::<f32>()
            .expect("f32 data")
            .iter()
            .map(|&frames| held(frames, pace))
            .collect()
    }
}

/// Frames a phoneme predicted to last `frames` is given at `pace`, which
/// is never none. `pace` is above zero, so the cast is of a finite count.
fn held(frames: f32, pace: f32) -> usize {
    (frames / pace).round_ties_even().max(1.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slower_pace_holds_a_phoneme_longer_and_none_is_held_for_nothing() {
        assert_eq!(held(4.0, 1.0), 4);
        assert_eq!(held(4.0, 0.85), 5);
        assert_eq!(held(0.2, 2.0), 1);
    }
}

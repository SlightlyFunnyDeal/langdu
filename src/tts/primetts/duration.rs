//! How long each symbol lasts, as its speaker says it.

use burn::prelude::*;
use burn::tensor::activation::relu;

use super::encoder::{norm, normed};
use crate::tts::Error;
use crate::tts::layers::{Conv, LayerNorm};
use crate::tts::weights::Weights;

const PREFIX: &str = "dp";

/// The duration predictor: two convolutions, each normalized, and a
/// projection to the logarithm of a count of frames.
#[derive(Debug)]
pub(super) struct Durations {
    speaker: Conv,
    layers: [(Conv, LayerNorm); 2],
    projection: Conv,
}

impl Durations {
    pub(super) fn read(weights: &mut Weights<'_>) -> Result<Self, Error> {
        let mut layer = |at: usize| -> Result<(Conv, LayerNorm), Error> {
            Ok((
                Conv::same(weights, &format!("{PREFIX}.conv_{at}"), 1)?,
                norm(weights, &format!("{PREFIX}.norm_{at}"))?,
            ))
        };
        let layers = [layer(1)?, layer(2)?];
        Ok(Self {
            speaker: Conv::same(weights, &format!("{PREFIX}.cond"), 1)?,
            layers,
            projection: Conv::same(weights, &format!("{PREFIX}.proj"), 1)?,
        })
    }

    /// Frames each symbol of `[1, width, symbols]` lasts when `speaker`,
    /// `[1, width, 1]`, says it at `pace`.
    pub(super) fn of(&self, encoded: Tensor<3>, speaker: Tensor<3>, pace: f32) -> Vec<usize> {
        let mut x = encoded + self.speaker.forward(speaker);
        for (conv, norm) in &self.layers {
            x = normed(norm, relu(conv.forward(x)));
        }
        self.projection
            .forward(x)
            .into_data()
            .as_slice::<f32>()
            .expect("f32 data")
            .iter()
            .map(|&logarithm| held(logarithm, pace))
            .collect()
    }
}

/// Frames a symbol is given at `pace` for the logarithm of how many it was
/// predicted to last. `pace` is above zero, and a count past what a `usize`
/// holds, or one that is no number, saturates rather than wraps.
fn held(logarithm: f32, pace: f32) -> usize {
    (logarithm.exp() / pace).ceil() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_is_held_for_every_frame_it_reaches_into() {
        assert_eq!(held(0.0, 1.0), 1);
        assert_eq!(held(1.0, 1.0), 3);
        assert_eq!(held(1.0, 0.5), 6);
        assert_eq!(held(-3.0, 1.0), 1);
    }
}

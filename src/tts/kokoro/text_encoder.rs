//! The text encoder: what each phoneme sounds like, before anything says
//! how long it lasts.

use burn::prelude::*;
use burn::tensor::activation::leaky_relu;
use burn::tensor::module::embedding;

use crate::tts::Error;
use crate::tts::layers::{BiLstm, Conv, LayerNorm};
use crate::tts::weights::Weights;

/// What a variance is kept clear of zero by.
const EPSILON: f64 = 1e-5;

/// The slope the convolutions' activations leak with.
const LEAK: f64 = 0.2;

const PREFIX: &str = "text_encoder.module";

/// Phoneme ids to one feature column per phoneme.
#[derive(Debug)]
pub(super) struct TextEncoder {
    phonemes: Tensor<2>,
    convs: Vec<(Conv, LayerNorm)>,
    lstm: BiLstm,
}

impl TextEncoder {
    pub(super) fn read(weights: &mut Weights<'_>, depth: usize) -> Result<Self, Error> {
        let convs = (0..depth)
            .map(|at| {
                let conv = Conv::same(weights, &format!("{PREFIX}.cnn.{at}.0"), 1)?;
                let named = |part: &str| format!("{PREFIX}.cnn.{at}.1.{part}");
                let norm = LayerNorm::read(weights, &named("gamma"), &named("beta"), EPSILON)?;
                Ok((conv, norm))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self {
            phonemes: weights.take(&format!("{PREFIX}.embedding.weight"))?,
            convs,
            lstm: BiLstm::read(weights, &format!("{PREFIX}.lstm"))?,
        })
    }

    /// `[1, phonemes]` ids to `[1, phonemes, width]`.
    pub(super) fn forward(&self, ids: Tensor<2, Int>) -> Tensor<3> {
        let mut x = embedding(self.phonemes.clone(), ids);
        for (conv, norm) in &self.convs {
            let convolved = conv.forward(x.swap_dims(1, 2)).swap_dims(1, 2);
            x = leaky_relu(norm.forward(convolved), LEAK);
        }
        self.lstm.forward(x)
    }
}

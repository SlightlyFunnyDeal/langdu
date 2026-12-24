//! The phoneme-level BERT: an ALBERT, one layer applied over and over to
//! phonemes embedded narrower than the layer is wide.

use burn::prelude::*;
use burn::tensor::activation::{gelu_approximate, softmax};
use burn::tensor::module::embedding;

use super::config::AlbertConfig;
use crate::tts::Error;
use crate::tts::layers::{LayerNorm, Linear};
use crate::tts::weights::Weights;

/// What a variance is kept clear of zero by.
const EPSILON: f64 = 1e-12;

const EMBEDDINGS: &str = "bert.module.embeddings";
const ENCODER: &str = "bert.module.encoder";
const LAYER: &str = "bert.module.encoder.albert_layer_groups.0.albert_layers.0";

/// The BERT, from phoneme ids to one hidden state per phoneme.
#[derive(Debug)]
pub(super) struct Albert {
    phonemes: Tensor<2>,
    /// A row per position, the one token type every phoneme has added in.
    placed: Tensor<2>,
    embedded: LayerNorm,
    /// From the embedding's width to the layer's.
    widened: Linear,
    layer: SharedLayer,
    repeats: usize,
}

impl Albert {
    pub(super) fn read(weights: &mut Weights<'_>, config: &AlbertConfig) -> Result<Self, Error> {
        let named = |part: &str| format!("{EMBEDDINGS}.{part}");
        let positions: Tensor<2> = weights.take(&named("position_embeddings.weight"))?;
        let kinds: Tensor<2> = weights.take(&named("token_type_embeddings.weight"))?;
        Ok(Self {
            phonemes: weights.take(&named("word_embeddings.weight"))?,
            placed: positions + kinds.narrow(0, 0, 1),
            embedded: norm(weights, &named("LayerNorm"))?,
            widened: Linear::read(weights, &format!("{ENCODER}.embedding_hidden_mapping_in"))?,
            layer: SharedLayer::read(weights, config.num_attention_heads)?,
            repeats: config.num_hidden_layers,
        })
    }

    /// The longest run of ids there is a position for.
    pub(super) fn reach(&self) -> usize {
        self.placed.dims()[0]
    }

    /// `[1, phonemes]` ids to `[1, phonemes, width]`.
    pub(super) fn forward(&self, ids: Tensor<2, Int>) -> Tensor<3> {
        let [_, length] = ids.dims();
        let placed = self.placed.clone().narrow(0, 0, length).unsqueeze::<3>();
        let embedded = self
            .embedded
            .forward(embedding(self.phonemes.clone(), ids) + placed);
        let mut hidden = self.widened.forward(embedded);
        for _ in 0..self.repeats {
            hidden = self.layer.forward(hidden);
        }
        hidden
    }
}

/// The layer every pass of the BERT goes through.
#[derive(Debug)]
struct SharedLayer {
    query: Linear,
    key: Linear,
    value: Linear,
    dense: Linear,
    attended: LayerNorm,
    ffn: Linear,
    ffn_output: Linear,
    settled: LayerNorm,
    heads: usize,
}

impl SharedLayer {
    fn read(weights: &mut Weights<'_>, heads: usize) -> Result<Self, Error> {
        let mut linear = |part: &str| Linear::read(weights, &format!("{LAYER}.{part}"));
        Ok(Self {
            query: linear("attention.query")?,
            key: linear("attention.key")?,
            value: linear("attention.value")?,
            dense: linear("attention.dense")?,
            ffn: linear("ffn")?,
            ffn_output: linear("ffn_output")?,
            attended: norm(weights, &format!("{LAYER}.attention.LayerNorm"))?,
            settled: norm(weights, &format!("{LAYER}.full_layer_layer_norm"))?,
            heads,
        })
    }

    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let [batch, length, width] = x.dims();
        let per_head = width / self.heads;
        let headed = |projected: Tensor<3>| {
            projected
                .reshape([batch, length, self.heads, per_head])
                .swap_dims(1, 2)
        };
        let query = headed(self.query.forward(x.clone()));
        let key = headed(self.key.forward(x.clone()));
        let value = headed(self.value.forward(x.clone()));
        let scores = query.matmul(key.swap_dims(2, 3)) / (per_head as f64).sqrt();
        let mixed = softmax(scores, 3)
            .matmul(value)
            .swap_dims(1, 2)
            .reshape([batch, length, width]);
        let attended = self.attended.forward(x + self.dense.forward(mixed));
        let fed = gelu_approximate(self.ffn.forward(attended.clone()));
        self.settled
            .forward(attended + self.ffn_output.forward(fed))
    }
}

fn norm(weights: &mut Weights<'_>, prefix: &str) -> Result<LayerNorm, Error> {
    LayerNorm::read(
        weights,
        &format!("{prefix}.weight"),
        &format!("{prefix}.bias"),
        EPSILON,
    )
}

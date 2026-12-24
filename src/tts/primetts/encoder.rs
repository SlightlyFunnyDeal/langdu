//! The text encoder: symbols, each with its tone and its language, to what
//! the voice says for each - a mean and the logarithm of a spread - through
//! attention that knows how far apart two symbols are.

use burn::prelude::*;
use burn::tensor::activation::{relu, softmax};
use burn::tensor::module::embedding;

use crate::tts::Error;
use crate::tts::layers::{Conv, LayerNorm};
use crate::tts::stft::halves;
use crate::tts::weights::Weights;

const PREFIX: &str = "enc_p";

/// What a variance is kept clear of zero by.
const EPSILON: f64 = 1e-5;

/// What the encoder makes of an utterance, each `[1, width, symbols]`.
#[derive(Debug)]
pub(super) struct Encoded {
    /// What the duration predictor reads.
    pub(super) hidden: Tensor<3>,
    pub(super) mean: Tensor<3>,
    pub(super) log_scale: Tensor<3>,
}

#[derive(Debug)]
pub(super) struct Encoder {
    symbols: Tensor<2>,
    tones: Tensor<2>,
    languages: Tensor<2>,
    layers: Vec<Layer>,
    /// To the mean and the logarithm of the spread, one after the other.
    projection: Conv,
    heads: usize,
}

impl Encoder {
    pub(super) fn read(
        weights: &mut Weights<'_>,
        depth: usize,
        heads: usize,
    ) -> Result<Self, Error> {
        let mut table = |name: &str| weights.take(&format!("{PREFIX}.{name}.weight"));
        let (symbols, tones, languages) =
            (table("emb_phone")?, table("emb_tone")?, table("emb_lang")?);
        Ok(Self {
            symbols,
            tones,
            languages,
            layers: (0..depth)
                .map(|at| Layer::read(weights, at))
                .collect::<Result<_, Error>>()?,
            projection: Conv::same(weights, &format!("{PREFIX}.proj"), 1)?,
            heads,
        })
    }

    /// How many symbols, tones and languages there is a row for.
    pub(super) fn reach(&self) -> [usize; 3] {
        [&self.symbols, &self.tones, &self.languages].map(|table| table.dims()[0])
    }

    /// `[1, symbols]` of each to what is said for each symbol.
    pub(super) fn forward(&self, [ids, tones, languages]: [Tensor<2, Int>; 3]) -> Encoded {
        let [_, length] = ids.dims();
        let [_, width] = self.symbols.dims();
        let embedded = embedding(self.symbols.clone(), ids)
            + embedding(self.tones.clone(), tones)
            + embedding(self.languages.clone(), languages);
        let mut hidden = (embedded * (width as f64).sqrt()).swap_dims(1, 2);
        if let Some(first) = self.layers.first() {
            let apart = apart(length, first.reach(), &hidden.device());
            for layer in &self.layers {
                hidden = layer.forward(hidden, &apart, self.heads);
            }
        }
        let [mean, log_scale] = halves(self.projection.forward(hidden.clone()));
        Encoded {
            hidden,
            mean,
            log_scale,
        }
    }
}

/// The normalization stored under `prefix`.
pub(super) fn norm(weights: &mut Weights<'_>, prefix: &str) -> Result<LayerNorm, Error> {
    LayerNorm::read(
        weights,
        &format!("{prefix}.gamma"),
        &format!("{prefix}.beta"),
        EPSILON,
    )
}

/// `x`, `[1, channels, time]`, normalized over its channels.
pub(super) fn normed(norm: &LayerNorm, x: Tensor<3>) -> Tensor<3> {
    norm.forward(x.swap_dims(1, 2)).swap_dims(1, 2)
}

/// Which of the distances attention has an embedding for lies between two
/// symbols: `[1, length, length, 2 * reach + 1]`, a one where the second
/// symbol is that many after the first, counted from `reach` before it,
/// and nothing for a pair further apart.
fn apart(length: usize, reach: usize, device: &Device) -> Tensor<4> {
    let distances = 2 * reach + 1;
    let mut placed = vec![0.0_f32; length * length * distances];
    for from in 0..length {
        for to in from.saturating_sub(reach)..(from + reach + 1).min(length) {
            placed[(from * length + to) * distances + to + reach - from] = 1.0;
        }
    }
    Tensor::<1>::from_floats(placed.as_slice(), device).reshape([1, length, length, distances])
}

/// One layer: attention, then a feed-forward of two convolutions, each
/// added to what it was given and normalized.
#[derive(Debug)]
struct Layer {
    query: Conv,
    key: Conv,
    value: Conv,
    output: Conv,
    /// What a key and a value are at each distance from the query,
    /// `[distances, width of a head]`, the heads sharing them.
    keys_apart: Tensor<2>,
    values_apart: Tensor<2>,
    attended: LayerNorm,
    widened: Conv,
    narrowed: Conv,
    settled: LayerNorm,
}

impl Layer {
    fn read(weights: &mut Weights<'_>, at: usize) -> Result<Self, Error> {
        let attention = format!("{PREFIX}.encoder.attn_layers.{at}");
        let feed_forward = format!("{PREFIX}.encoder.ffn_layers.{at}");
        let mut pointwise = |part: &str| Conv::same(weights, &format!("{attention}.{part}"), 1);
        let (query, key, value, output) = (
            pointwise("conv_q")?,
            pointwise("conv_k")?,
            pointwise("conv_v")?,
            pointwise("conv_o")?,
        );
        let mut distances = |name: &str| -> Result<Tensor<2>, Error> {
            let stored: Tensor<3> = weights.take(&format!("{attention}.{name}"))?;
            Ok(stored.squeeze_dim(0))
        };
        let (keys_apart, values_apart) = (distances("emb_rel_k")?, distances("emb_rel_v")?);
        let mut norm = |name: &str| norm(weights, &format!("{PREFIX}.encoder.{name}.{at}"));
        let (attended, settled) = (norm("norm_layers_1")?, norm("norm_layers_2")?);
        Ok(Self {
            query,
            key,
            value,
            output,
            keys_apart,
            values_apart,
            attended,
            settled,
            widened: Conv::same(weights, &format!("{feed_forward}.conv_1"), 1)?,
            narrowed: Conv::same(weights, &format!("{feed_forward}.conv_2"), 1)?,
        })
    }

    /// How many symbols either side a distance is told apart over.
    fn reach(&self) -> usize {
        self.keys_apart.dims()[0] / 2
    }

    fn forward(&self, x: Tensor<3>, apart: &Tensor<4>, heads: usize) -> Tensor<3> {
        let attended = normed(&self.attended, x.clone() + self.attend(x, apart, heads));
        let fed = self
            .narrowed
            .forward(relu(self.widened.forward(attended.clone())));
        normed(&self.settled, attended + fed)
    }

    /// Every symbol's mix of the others, a pair's weight and what is mixed
    /// in both shifted by how far apart the two are.
    fn attend(&self, x: Tensor<3>, apart: &Tensor<4>, heads: usize) -> Tensor<3> {
        let [_, width, length] = x.dims();
        let per_head = width / heads;
        let [distances, _] = self.keys_apart.dims();
        let headed =
            |projected: Tensor<3>| projected.reshape([heads, per_head, length]).swap_dims(1, 2);
        let query = headed(self.query.forward(x.clone())) / (per_head as f64).sqrt();
        let key = headed(self.key.forward(x.clone()));
        let value = headed(self.value.forward(x));

        let towards = query
            .clone()
            .reshape([heads * length, per_head])
            .matmul(self.keys_apart.clone().transpose())
            .reshape([heads, length, 1, distances]);
        let shifted = (towards * apart.clone())
            .sum_dim(3)
            .reshape([heads, length, length]);
        let weights = softmax(query.matmul(key.swap_dims(1, 2)) + shifted, 2);

        let weights_apart = (weights.clone().unsqueeze_dim::<4>(3) * apart.clone())
            .sum_dim(2)
            .reshape([heads * length, distances]);
        let mixed = weights.matmul(value)
            + weights_apart
                .matmul(self.values_apart.clone())
                .reshape([heads, length, per_head]);
        self.output
            .forward(mixed.swap_dims(1, 2).reshape([1, width, length]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_is_placed_by_how_far_the_second_is_after_the_first() {
        let apart = apart(4, 1, &Device::flex()).into_data();
        let apart = apart.as_slice::<f32>().expect("f32 data");
        let at = |from: usize, to: usize| &apart[(from * 4 + to) * 3..][..3];

        assert_eq!(at(1, 0), [1.0, 0.0, 0.0]);
        assert_eq!(at(1, 1), [0.0, 1.0, 0.0]);
        assert_eq!(at(1, 2), [0.0, 0.0, 1.0]);
        assert_eq!(at(1, 3), [0.0, 0.0, 0.0]);
        assert_eq!(at(3, 0), [0.0, 0.0, 0.0]);
    }
}

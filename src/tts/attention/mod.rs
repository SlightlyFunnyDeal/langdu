//! Grouped-query attention, optionally with per-head query and key
//! normalisation.

mod cache;
mod mask;

use burn::nn::{Linear, LinearConfig, RmsNorm, RmsNormConfig};
use burn::prelude::*;
use burn::tensor::activation::softmax;

use crate::tts::rotary::Rotary;

pub use cache::KeyValueCache;
pub use mask::{Attended, attention_mask};

/// How wide an attention layer is.
#[derive(Debug, Clone, Copy)]
pub struct AttentionConfig {
    /// Width of the residual stream the layer reads and writes.
    pub hidden_size: usize,
    /// Query heads.
    pub num_heads: usize,
    /// Key and value heads.
    pub num_key_value_heads: usize,
    /// Width of one head.
    pub head_dim: usize,
    /// Epsilon of the norms.
    pub rms_norm_eps: f64,
    /// Whether queries and keys are normalised per head.
    ///
    /// Qwen3's decoders carry those norms and the speech tokenizer's
    /// pre-transformer does not, so which it is comes from the checkpoint
    /// being loaded. Setting it wrongly is caught at load: the norms are
    /// parameters, so claiming them of a checkpoint without them leaves them
    /// unfilled, and denying them of a checkpoint with them leaves its
    /// tensors unplaced.
    pub qk_norm: bool,
}

impl AttentionConfig {
    /// Builds the layer with uninitialised weights, for a loader to fill.
    ///
    /// # Panics
    ///
    /// Panics if the query heads are not a whole multiple of the key and
    /// value heads, which leaves some query head without a key to attend to.
    #[must_use]
    pub fn init(&self, device: &Device) -> GqaAttention {
        assert_eq!(
            self.num_heads % self.num_key_value_heads,
            0,
            "{} query heads do not divide into {} key/value heads",
            self.num_heads,
            self.num_key_value_heads
        );

        let query_dim = self.num_heads * self.head_dim;
        let key_value_dim = self.num_key_value_heads * self.head_dim;
        let projection = |inputs, outputs| {
            LinearConfig::new(inputs, outputs)
                .with_bias(false)
                .init(device)
        };
        let head_norm = || {
            self.qk_norm.then(|| {
                RmsNormConfig::new(self.head_dim)
                    .with_epsilon(self.rms_norm_eps)
                    .init(device)
            })
        };

        GqaAttention {
            query: projection(self.hidden_size, query_dim),
            key: projection(self.hidden_size, key_value_dim),
            value: projection(self.hidden_size, key_value_dim),
            output: projection(query_dim, self.hidden_size),
            query_norm: head_norm(),
            key_norm: head_norm(),
            num_heads: self.num_heads,
            num_key_value_heads: self.num_key_value_heads,
            head_dim: self.head_dim,
        }
    }
}

/// Grouped-query attention: every key head serves several query heads.
#[derive(Module, Debug)]
pub struct GqaAttention {
    query: Linear,
    key: Linear,
    value: Linear,
    output: Linear,
    query_norm: Option<RmsNorm>,
    key_norm: Option<RmsNorm>,
    num_heads: usize,
    num_key_value_heads: usize,
    head_dim: usize,
}

impl GqaAttention {
    /// Attends over `x`, shaped `(batch, seq, hidden)`, appending its keys
    /// and values to `cache`.
    ///
    /// The cache decides which positions these are: rotation starts where the
    /// cache ends, so a caller cannot rotate by one offset and attend at
    /// another. `mask` marks, by `true`, the pairs a query may not attend,
    /// the cache's unwritten tail among them.
    #[must_use]
    pub fn forward(
        &self,
        x: Tensor<3>,
        rotary: &Rotary,
        cache: &mut KeyValueCache,
        mask: Option<Tensor<4, Bool>>,
    ) -> Tensor<3> {
        let [batch, seq_len, _] = x.dims();
        let start = cache.len();

        let heads = |projected: Tensor<3>, count: usize| {
            projected
                .reshape([batch, seq_len, count, self.head_dim])
                .swap_dims(1, 2)
        };
        let query = heads(self.query.forward(x.clone()), self.num_heads);
        let key = heads(self.key.forward(x.clone()), self.num_key_value_heads);
        let value = heads(self.value.forward(x), self.num_key_value_heads);

        let query = rotary.apply(normed(query, self.query_norm.as_ref()), start);
        let key = rotary.apply(normed(key, self.key_norm.as_ref()), start);
        let (key, value) = cache.append(key, value);
        let attended = self.attend(query, key, value, mask);

        self.output.forward(attended.swap_dims(1, 2).reshape([
            batch,
            seq_len,
            self.num_heads * self.head_dim,
        ]))
    }

    /// Attends `query` over one key head per group rather than over a copy
    /// of each per query head.
    ///
    /// Query head `h` reads key head `h / repeat`, so folding a group's
    /// query heads into its own row axis is that pairing with the copy left
    /// out: `(rows, heads, seq, width)` read as
    /// `(rows, groups, repeat * seq, width)` is the same bytes in the same
    /// order. The scores are read back the other way round to be masked,
    /// since a mask is per query head and says nothing about groups.
    fn attend(
        &self,
        query: Tensor<4>,
        key: Tensor<4>,
        value: Tensor<4>,
        mask: Option<Tensor<4, Bool>>,
    ) -> Tensor<4> {
        let [rows, heads, seq, head_dim] = query.dims();
        let groups = self.num_key_value_heads;
        let repeat = heads / groups;
        let attended = key.dims()[2];

        let scale = 1.0 / (head_dim as f32).sqrt();
        let grouped = query.reshape([rows, groups, repeat * seq, head_dim]);
        let weights = grouped.matmul(key.swap_dims(2, 3)).mul_scalar(scale);

        let weights = match mask {
            Some(mask) => weights
                .reshape([rows, heads, seq, attended])
                .mask_fill(mask, f32::NEG_INFINITY)
                .reshape([rows, groups, repeat * seq, attended]),
            None => weights,
        };

        softmax(weights, 3)
            .matmul(value)
            .reshape([rows, heads, seq, head_dim])
    }
}

fn normed(heads: Tensor<4>, norm: Option<&RmsNorm>) -> Tensor<4> {
    match norm {
        Some(norm) => norm.forward(heads),
        None => heads,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::test_support::assert_close;

    /// The pairing the grouped attention replaced: every key head copied so
    /// that it backs `repeat` consecutive query heads, which is the layout
    /// the weights were trained in. Kept as what the grouped form is held
    /// equal to.
    fn repeat_key_value(tensor: Tensor<4>, repeat: usize) -> Tensor<4> {
        if repeat == 1 {
            return tensor;
        }

        let [batch, heads, len, head_dim] = tensor.dims();
        tensor.unsqueeze_dim::<5>(2).repeat_dim(2, repeat).reshape([
            batch,
            heads * repeat,
            len,
            head_dim,
        ])
    }

    /// Attention at the full width, over the widened keys and values.
    fn attended_by_widening(
        attention: &GqaAttention,
        query: Tensor<4>,
        key: Tensor<4>,
        mask: Option<Tensor<4, Bool>>,
    ) -> Tensor<4> {
        let repeat = query.dims()[1] / key.dims()[1];
        let scale = 1.0 / (attention.head_dim as f32).sqrt();
        let widened = repeat_key_value(key, repeat);

        let weights = query
            .matmul(widened.clone().swap_dims(2, 3))
            .mul_scalar(scale);
        let weights = match mask {
            Some(mask) => weights.mask_fill(mask, f32::NEG_INFINITY),
            None => weights,
        };

        softmax(weights, 3).matmul(widened)
    }

    /// Distinct values throughout, so that a head paired with the wrong
    /// group shows rather than averaging out.
    fn ramp(shape: [usize; 4], device: &Device) -> Tensor<4> {
        let count: usize = shape.iter().product();
        let values: Vec<f32> = (0..count).map(|step| step as f32 * 0.01).collect();

        Tensor::<1>::from_floats(values.as_slice(), device).reshape(shape)
    }

    fn config() -> AttentionConfig {
        AttentionConfig {
            hidden_size: 8,
            num_heads: 4,
            num_key_value_heads: 2,
            head_dim: 4,
            rms_norm_eps: 1e-6,
            qk_norm: true,
        }
    }

    /// What the next `appended` positions may not attend of a buffer holding
    /// `capacity`, which is the step [`crate::tts::StackState`] takes for a stack.
    fn masking(capacity: usize, cached: usize, appended: usize) -> Option<Tensor<4, Bool>> {
        attention_mask(
            &Attended {
                cached,
                appended,
                capacity,
                sliding_window: None,
                padding: &[],
            },
            &Device::flex(),
        )
    }

    #[test]
    fn attention_keeps_the_shape_of_its_input() {
        let device = Device::flex();
        let attention = config().init(&device);
        let rotary = Rotary::new(4, 16, 10_000.0, &device);
        let mut cache = KeyValueCache::new(3);
        let x = Tensor::<3>::from_floats([[[0.5; 8]; 3]], &device);

        let out = attention.forward(x, &rotary, &mut cache, masking(3, 0, 3));

        assert_eq!(out.dims(), [1, 3, 8]);
        assert_eq!(cache.len(), 3);
    }

    /// Feeding a sequence one position at a time must reach the same state as
    /// feeding it whole; if it does not, generation diverges from the prefill
    /// it continues.
    #[test]
    fn stepping_matches_attending_all_at_once() {
        let device = Device::flex();
        let attention = config().init(&device);
        let rotary = Rotary::new(4, 16, 10_000.0, &device);
        let x = Tensor::<3>::from_floats(
            [[
                [0.1, -0.2, 0.3, 0.4, -0.5, 0.6, 0.7, -0.8],
                [0.9; 8],
                [-0.3; 8],
            ]],
            &device,
        );

        let mut whole = KeyValueCache::new(3);
        let expected = attention.forward(x.clone(), &rotary, &mut whole, masking(3, 0, 3));

        let mut stepped = KeyValueCache::new(3);
        let steps: Vec<_> = (0..3)
            .map(|position| {
                attention.forward(
                    x.clone().narrow(1, position, 1),
                    &rotary,
                    &mut stepped,
                    masking(3, position, 1),
                )
            })
            .collect();

        assert_eq!(stepped.len(), 3);
        assert_close(Tensor::cat(steps, 1), expected, 1e-5);
    }

    #[test]
    fn a_cleared_cache_starts_over() {
        let device = Device::flex();
        let attention = config().init(&device);
        let rotary = Rotary::new(4, 16, 10_000.0, &device);
        let mut cache = KeyValueCache::new(2);
        let x = Tensor::<3>::from_floats([[[0.5; 8]; 2]], &device);

        let first = attention.forward(x.clone(), &rotary, &mut cache, masking(2, 0, 2));
        assert!(!cache.is_empty());
        cache.clear();
        assert!(cache.is_empty());
        let second = attention.forward(x, &rotary, &mut cache, masking(2, 0, 2));

        assert_close(second, first, 1e-6);
    }

    /// The claim the grouped attention rests on, against the copy it
    /// replaced: reading a group's query heads as extra rows of that group
    /// is the same attention as giving each query head its own copy of the
    /// key head it reads. Over a prefill, over a step, and unmasked.
    #[test]
    fn grouping_the_query_matches_widening_the_keys() {
        let device = Device::flex();
        let attention = config().init(&device);
        let cases = [
            ([1, 4, 3, 4], [1, 2, 3, 4], masking(3, 0, 3)),
            ([1, 4, 1, 4], [1, 2, 5, 4], masking(5, 2, 1)),
            ([1, 4, 3, 4], [1, 2, 3, 4], None),
        ];

        for (query, keys, masked) in cases {
            let query = ramp(query, &device);
            let keys = ramp(keys, &device);

            let grouped =
                attention.attend(query.clone(), keys.clone(), keys.clone(), masked.clone());
            let widened = attended_by_widening(&attention, query, keys, masked);

            assert_eq!(grouped.dims()[1], config().num_heads);
            assert_close(grouped, widened, 1e-6);
        }
    }
}

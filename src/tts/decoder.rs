//! The decoder block both the talker and the code predictor are stacks of.

use burn::module::Param;
use burn::nn::{Linear, LinearConfig, RmsNorm, RmsNormConfig};
use burn::prelude::*;
use burn::tensor::activation::silu;

use crate::tts::attention::{
    Attended, AttentionConfig, GqaAttention, KeyValueCache, attention_mask,
};
use crate::tts::padding::Padded;
use crate::tts::rotary::Rotary;

/// How wide a decoder block is.
#[derive(Debug, Clone, Copy)]
pub struct DecoderConfig {
    /// The block's attention.
    pub attention: AttentionConfig,
    /// Width of the MLP's hidden layer.
    pub intermediate_size: usize,
    /// Whether each branch's output is scaled per channel before it rejoins
    /// the residual stream.
    ///
    /// The speech tokenizer's pre-transformer is trained with those scales
    /// and Qwen3's decoders are not, so which it is comes from the checkpoint
    /// being loaded.
    pub layer_scale: bool,
}

impl DecoderConfig {
    /// Builds the block with uninitialised weights, for a loader to fill.
    #[must_use]
    pub fn init(&self, device: &Device) -> DecoderBlock {
        let hidden_size = self.attention.hidden_size;
        let norm = || {
            RmsNormConfig::new(hidden_size)
                .with_epsilon(self.attention.rms_norm_eps)
                .init(device)
        };
        let projection = |inputs, outputs| {
            LinearConfig::new(inputs, outputs)
                .with_bias(false)
                .init(device)
        };
        let scale = || {
            self.layer_scale
                .then(|| Param::from_tensor(Tensor::ones([hidden_size], device)))
        };

        DecoderBlock {
            attention_norm: norm(),
            attention: self.attention.init(device),
            attention_scale: scale(),
            mlp_norm: norm(),
            gate: projection(hidden_size, self.intermediate_size),
            up: projection(hidden_size, self.intermediate_size),
            down: projection(self.intermediate_size, hidden_size),
            mlp_scale: scale(),
        }
    }
}

/// One pre-norm decoder block: attention, then a gated MLP, each added back
/// into the residual stream.
#[derive(Module, Debug)]
pub struct DecoderBlock {
    attention_norm: RmsNorm,
    attention: GqaAttention,
    attention_scale: Option<Param<Tensor<1>>>,
    mlp_norm: RmsNorm,
    gate: Linear,
    up: Linear,
    down: Linear,
    mlp_scale: Option<Param<Tensor<1>>>,
}

impl DecoderBlock {
    /// Runs `x`, shaped `(batch, seq, hidden)`, through the block.
    #[must_use]
    pub fn forward(
        &self,
        x: Tensor<3>,
        rotary: &Rotary,
        cache: &mut KeyValueCache,
        mask: Option<Tensor<4, Bool>>,
    ) -> Tensor<3> {
        let attended =
            self.attention
                .forward(self.attention_norm.forward(x.clone()), rotary, cache, mask);
        let x = x.add(scaled(attended, self.attention_scale.as_ref()));

        let normed = self.mlp_norm.forward(x.clone());
        x.add(scaled(self.mlp(normed), self.mlp_scale.as_ref()))
    }

    fn mlp(&self, x: Tensor<3>) -> Tensor<3> {
        let gated = silu(self.gate.forward(x.clone()));
        self.down.forward(gated.mul(self.up.forward(x)))
    }
}

fn scaled(branch: Tensor<3>, scale: Option<&Param<Tensor<1>>>) -> Tensor<3> {
    match scale {
        Some(scale) => branch.mul(scale.val().unsqueeze()),
        None => branch,
    }
}

/// How deep a stack of decoder blocks is, and how it attends.
#[derive(Debug, Clone, Copy)]
pub struct StackConfig {
    /// The shape of every block in the stack.
    pub block: DecoderConfig,
    /// Blocks in the stack.
    pub num_layers: usize,
    /// Base frequency of the rotary embedding.
    pub rope_theta: f64,
    /// How many positions, counting itself, a query may attend back over.
    ///
    /// `None` lets every query reach the whole past.
    pub sliding_window: Option<usize>,
}

impl StackConfig {
    /// Builds the stack with uninitialised weights, for a loader to fill.
    #[must_use]
    pub fn init(&self, device: &Device) -> DecoderStack {
        DecoderStack {
            blocks: (0..self.num_layers)
                .map(|_| self.block.init(device))
                .collect(),
            config: *self,
        }
    }

    /// The same, for a batch: the table reaches everything the batch has read
    /// and may yet draw, and the padding is the batch's own.
    ///
    /// One call rather than two, because the layout and the padding declared
    /// beside it have to agree — a batch padded by one rule and masked by
    /// another is a row attending a position belonging to another sentence.
    #[must_use]
    pub(crate) fn state_over(&self, padded: &Padded, budget: usize, device: &Device) -> StackState {
        self.state(padded.width() + budget, device)
            .with_padding(padded.padding().to_vec())
    }

    /// Builds the running state the stack needs, tuned to match it and
    /// reaching `max_positions`.
    ///
    /// That reach sizes the rotary table and the key-value buffers alike, so
    /// it is what the pass will attend rather than what the checkpoint can
    /// address: the caches are allocated to it once, and a pass that ran past
    /// it would panic rather than grow. For a stack that only ever prefills
    /// it is however many positions are in hand.
    ///
    /// It is what a step costs as well as what it may hold. Every query
    /// attends the whole buffer, so a caller that allows more frames than
    /// its sentences will use pays for them at every step, not only in the
    /// allocation.
    #[must_use]
    pub fn state(&self, max_positions: usize, device: &Device) -> StackState {
        StackState {
            rotary: Rotary::new(
                self.block.attention.head_dim,
                max_positions,
                self.rope_theta,
                device,
            ),
            caches: vec![KeyValueCache::new(max_positions); self.num_layers],
            padding: Vec::new(),
        }
    }
}

/// What a stack carries between calls: the rotary table it shares, one
/// key-value cache per block, and which of each row's leading positions are
/// padding.
///
/// [`StackConfig::state`] builds it from the configuration the weights were
/// built from, so a state made that way agrees with them; how far the table
/// must reach is the only part it cannot know.
#[derive(Debug, Clone)]
pub struct StackState {
    rotary: Rotary,
    caches: Vec<KeyValueCache>,
    padding: Vec<usize>,
}

impl StackState {
    /// Positions the stack has attended so far.
    #[must_use]
    pub fn len(&self) -> usize {
        self.caches.first().map_or(0, KeyValueCache::len)
    }

    /// Positions the stack's buffers reach, which is what a query attends
    /// over however few of them are written.
    fn capacity(&self) -> usize {
        self.caches.first().map_or(0, KeyValueCache::capacity)
    }

    /// Whether the stack has attended nothing yet.
    #[must_use]
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Forgets every position, readying the stack for an unrelated sequence.
    ///
    /// The padding is left alone: it describes the batch the state was built
    /// for, not what the caches happen to hold. The buffers are left alone
    /// too, a clear between frames wanting the positions back rather than
    /// the allocation.
    pub fn clear(&mut self) {
        for cache in &mut self.caches {
            cache.clear();
        }
    }

    /// Declares how many leading positions of each row are padding.
    ///
    /// A batch of sentences of unequal length is padded on the left, so that
    /// every row's last real position is the last column; those leading
    /// positions belong to no sentence and no query may attend them.
    #[must_use]
    pub fn with_padding(mut self, padding: Vec<usize>) -> Self {
        self.padding = padding;
        self
    }

    /// What the next `appended` positions may not attend, given everything
    /// the caches already hold and how far back the stack may look.
    fn mask(
        &self,
        sliding_window: Option<usize>,
        appended: usize,
        device: &Device,
    ) -> Option<Tensor<4, Bool>> {
        attention_mask(
            &Attended {
                cached: self.len(),
                appended,
                capacity: self.capacity(),
                sliding_window,
                padding: &self.padding,
            },
            device,
        )
    }
}

/// A stack of decoder blocks sharing one rotary table.
#[derive(Module, Debug)]
pub struct DecoderStack {
    blocks: Vec<DecoderBlock>,
    #[module(skip)]
    config: StackConfig,
}

impl DecoderStack {
    /// The configuration the stack was built from, which is what builds a
    /// state for it.
    #[must_use]
    pub const fn config(&self) -> &StackConfig {
        &self.config
    }

    /// Runs `x`, shaped `(batch, seq, hidden)`, through every block.
    ///
    /// Positions continue from what `state` has already attended. The mask
    /// takes the stack's own window, whichever stack `state` was built for;
    /// the rotary table is the state's.
    ///
    /// # Panics
    ///
    /// Panics if `state` was built for a stack of a different depth.
    #[must_use]
    pub fn forward(&self, x: Tensor<3>, state: &mut StackState) -> Tensor<3> {
        assert_eq!(
            self.blocks.len(),
            state.caches.len(),
            "a {}-block stack cannot run on a state holding {} caches",
            self.blocks.len(),
            state.caches.len()
        );

        let mask = state.mask(self.config.sliding_window, x.dims()[1], &x.device());
        self.blocks
            .iter()
            .zip(&mut state.caches)
            .fold(x, |x, (block, cache)| {
                block.forward(x, &state.rotary, cache, mask.clone())
            })
    }

    /// Blocks in the stack.
    #[must_use]
    #[cfg(test)]
    pub const fn depth(&self) -> usize {
        self.blocks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::attention::{Attended, attention_mask};
    use crate::tts::test_support::assert_close;

    /// The mask a prefill of `positions` from an empty cache wants.
    fn whole(positions: usize) -> Option<Tensor<4, Bool>> {
        masking(positions, 0, positions)
    }

    /// What the next `appended` positions may not attend of a buffer holding
    /// `capacity`.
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

    fn config() -> DecoderConfig {
        DecoderConfig {
            attention: AttentionConfig {
                hidden_size: 8,
                num_heads: 4,
                num_key_value_heads: 2,
                head_dim: 4,
                rms_norm_eps: 1e-6,
                qk_norm: true,
            },
            intermediate_size: 16,
            layer_scale: false,
        }
    }

    #[test]
    fn a_block_keeps_the_shape_of_its_input() {
        let device = Device::flex();
        let block = config().init(&device);
        let rotary = Rotary::new(4, 16, 10_000.0, &device);
        let mut cache = KeyValueCache::new(3);
        let x = Tensor::<3>::from_floats([[[0.5; 8]; 3]], &device);

        let out = block.forward(x, &rotary, &mut cache, whole(3));

        assert_eq!(out.dims(), [1, 3, 8]);
    }

    /// Both scales multiply a branch's output, so zeroing them leaves the
    /// residual stream to pass through untouched. A scale applied anywhere
    /// else - to the normed input, or after the add - would not.
    #[test]
    fn a_zeroed_layer_scale_silences_both_branches() {
        let device = Device::flex();
        let mut block = DecoderConfig {
            layer_scale: true,
            ..config()
        }
        .init(&device);
        let silent = || Some(Param::from_tensor(Tensor::zeros([8], &device)));
        block.attention_scale = silent();
        block.mlp_scale = silent();

        let rotary = Rotary::new(4, 16, 10_000.0, &device);
        let mut cache = KeyValueCache::new(2);
        let x = Tensor::<3>::from_floats([[[0.5; 8], [-0.25; 8]]], &device);

        let out = block.forward(x.clone(), &rotary, &mut cache, whole(2));

        assert_close(out, x, 1e-6);
    }

    #[test]
    fn stepping_matches_running_the_block_all_at_once() {
        let device = Device::flex();
        let block = config().init(&device);
        let rotary = Rotary::new(4, 16, 10_000.0, &device);
        let x = Tensor::<3>::from_floats(
            [[
                [0.1, -0.2, 0.3, 0.4, -0.5, 0.6, 0.7, -0.8],
                [0.9; 8],
                [-0.3; 8],
            ]],
            &device,
        );

        let mut all_at_once = KeyValueCache::new(3);
        let expected = block.forward(x.clone(), &rotary, &mut all_at_once, whole(3));

        let mut stepped = KeyValueCache::new(3);
        let steps: Vec<_> = (0..3)
            .map(|position| {
                let mask = masking(3, position, 1);
                block.forward(
                    x.clone().narrow(1, position, 1),
                    &rotary,
                    &mut stepped,
                    mask,
                )
            })
            .collect();

        assert_close(Tensor::cat(steps, 1), expected, 1e-5);
    }

    fn stack_config(sliding_window: Option<usize>) -> StackConfig {
        StackConfig {
            block: config(),
            num_layers: 2,
            rope_theta: 10_000.0,
            sliding_window,
        }
    }

    /// A windowed stack used to refuse to be stepped, because the square
    /// mask a step was given could not say which cached positions the window
    /// had left behind. Now it can, so stepping and prefilling agree.
    #[test]
    fn a_windowed_stack_steps_the_way_it_prefills() {
        let device = Device::flex();
        let config = stack_config(Some(2));
        let stack = config.init(&device);
        let x = Tensor::<3>::from_floats(
            [[
                [0.1, -0.2, 0.3, 0.4, -0.5, 0.6, 0.7, -0.8],
                [0.9; 8],
                [-0.3; 8],
                [0.45; 8],
            ]],
            &device,
        );

        let mut all_at_once = config.state(16, &device);
        let expected = stack.forward(x.clone(), &mut all_at_once);

        let mut stepped = config.state(16, &device);
        let prefilled = stack.forward(x.clone().narrow(1, 0, 2), &mut stepped);
        let steps: Vec<_> = (2..4)
            .map(|position| stack.forward(x.clone().narrow(1, position, 1), &mut stepped))
            .collect();

        assert_eq!(stepped.len(), 4);
        assert_close(
            Tensor::cat([vec![prefilled], steps].concat(), 1),
            expected,
            1e-5,
        );
    }

    /// The window is the stack's, so a state built for a stack of the same
    /// depth and no window cannot widen it.
    #[test]
    fn a_windowed_stack_keeps_its_window_on_another_stacks_state() {
        let device = Device::flex();
        let windowed = stack_config(Some(2));
        let stack = windowed.init(&device);
        let x = Tensor::<3>::from_floats([[[0.1; 8], [0.9; 8], [-0.3; 8], [0.45; 8]]], &device);

        let own = stack.forward(x.clone(), &mut windowed.state(4, &device));
        let others = stack.forward(x.clone(), &mut stack_config(None).state(4, &device));

        assert_close(others, own.clone(), 1e-6);
        let mut unwindowed = stack;
        unwindowed.config.sliding_window = None;
        let whole = unwindowed.forward(x, &mut windowed.state(4, &device));
        let apart: f32 = own.sub(whole).abs().max().into_scalar();
        assert!(apart > 1e-3, "the window changed nothing: {apart}");
    }

    /// Padding is a property of the batch, and the code predictor clears its
    /// state between frames without changing which rows are padded.
    #[test]
    fn clearing_a_state_keeps_its_padding() {
        let device = Device::flex();
        let config = stack_config(None);
        let mut state = config.state(16, &device).with_padding(vec![1, 0]);

        state.clear();

        assert_eq!(
            state
                .mask(None, 2, &device)
                .expect("padding forbids")
                .dims()[0],
            2
        );
    }
}

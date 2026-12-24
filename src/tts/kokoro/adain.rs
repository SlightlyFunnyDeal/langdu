//! Normalization steered by the speaker's style, and the residual block
//! built on it that the prosody predictor and the decoder share.

use std::f32::consts::FRAC_1_SQRT_2;

use burn::prelude::*;
use burn::tensor::activation::leaky_relu;
use burn::tensor::ops::ConvTransposeOptions;

use crate::tts::Error;
use crate::tts::layers::{Conv, ConvTranspose, Linear, standardized};
use crate::tts::weights::Weights;

/// What a variance is kept clear of zero by.
const EPSILON: f64 = 1e-5;

/// The slope the block's activations leak with.
const LEAK: f64 = 0.2;

/// A scale and a shift per channel, read off the style.
#[derive(Debug)]
struct Steering {
    fc: Linear,
}

impl Steering {
    fn read(weights: &mut Weights<'_>, prefix: &str) -> Result<Self, Error> {
        Ok(Self {
            fc: Linear::read(weights, &format!("{prefix}.fc"))?,
        })
    }

    /// `[1, channels]` twice: what to scale by, and what to add.
    fn of(&self, style: Tensor<2>) -> (Tensor<2>, Tensor<2>) {
        let steered = self.fc.forward(style);
        let [_, both] = steered.dims();
        let channels = both / 2;
        (
            steered.clone().narrow(1, 0, channels) + 1.0,
            steered.narrow(1, channels, channels),
        )
    }
}

/// Instance normalization over time, rescaled by the style.
#[derive(Debug)]
pub(super) struct AdaIn(Steering);

impl AdaIn {
    pub(super) fn read(weights: &mut Weights<'_>, prefix: &str) -> Result<Self, Error> {
        Steering::read(weights, prefix).map(Self)
    }

    /// `[1, channels, time]`, each channel normalized over its own time.
    pub(super) fn forward(&self, x: Tensor<3>, style: Tensor<2>) -> Tensor<3> {
        let (scale, shift) = self.0.of(style);
        standardized(x, 2, EPSILON) * scale.unsqueeze_dim(2) + shift.unsqueeze_dim(2)
    }
}

/// Layer normalization over channels, rescaled by the style.
#[derive(Debug)]
pub(super) struct AdaLayerNorm(Steering);

impl AdaLayerNorm {
    pub(super) fn read(weights: &mut Weights<'_>, prefix: &str) -> Result<Self, Error> {
        Steering::read(weights, prefix).map(Self)
    }

    /// `[1, time, channels]`, each step normalized over its own channels.
    pub(super) fn forward(&self, x: Tensor<3>, style: Tensor<2>) -> Tensor<3> {
        let (scale, shift) = self.0.of(style);
        standardized(x, 2, EPSILON) * scale.unsqueeze_dim(1) + shift.unsqueeze_dim(1)
    }
}

/// A residual block of two styled convolutions, which doubles the length
/// of what passes through it where it was trained to.
#[derive(Debug)]
pub(super) struct AdaInBlock {
    norm1: AdaIn,
    conv1: Conv,
    norm2: AdaIn,
    conv2: Conv,
    /// Changes the width of what skips the block, where the block does.
    shortcut: Option<Conv>,
    /// Doubles the length inside the block, where the block does.
    doubling: Option<ConvTranspose>,
}

impl AdaInBlock {
    /// Reads the block under `prefix`, which doubles if the checkpoint
    /// holds the transposed convolution that would.
    pub(super) fn read(weights: &mut Weights<'_>, prefix: &str) -> Result<Self, Error> {
        let named = |part: &str| format!("{prefix}.{part}");
        let conv1 = Conv::same(weights, &named("conv1"), 1)?;
        let [out, within] = conv1.channels();
        let shortcut = (out != within)
            .then(|| Conv::same(weights, &named("conv1x1"), 1))
            .transpose()?;
        let doubling = weights
            .holds(&named("pool.weight_v"))
            .then(|| {
                let depthwise = ConvTransposeOptions::new([2], [1], [1], [1], within);
                ConvTranspose::read(weights, &named("pool"), depthwise)
            })
            .transpose()?;
        Ok(Self {
            norm1: AdaIn::read(weights, &named("norm1"))?,
            conv1,
            norm2: AdaIn::read(weights, &named("norm2"))?,
            conv2: Conv::same(weights, &named("conv2"), 1)?,
            shortcut,
            doubling,
        })
    }

    pub(super) fn forward(&self, x: Tensor<3>, style: Tensor<2>) -> Tensor<3> {
        let mut skipped = x.clone();
        let mut inner = leaky_relu(self.norm1.forward(x, style.clone()), LEAK);
        if let Some(doubling) = &self.doubling {
            skipped = twice_as_long(skipped);
            inner = doubling.forward(inner);
        }
        if let Some(shortcut) = &self.shortcut {
            skipped = shortcut.forward(skipped);
        }
        let inner = self.conv1.forward(inner);
        let inner = leaky_relu(self.norm2.forward(inner, style), LEAK);
        (self.conv2.forward(inner) + skipped) * FRAC_1_SQRT_2
    }

    /// Whether what leaves the block is twice as long as what entered.
    pub(super) const fn is_doubling(&self) -> bool {
        self.doubling.is_some()
    }
}

/// Every step of `[1, channels, time]` held for two.
fn twice_as_long(x: Tensor<3>) -> Tensor<3> {
    let [batch, channels, time] = x.dims();
    x.unsqueeze_dim::<4>(3)
        .repeat_dim(3, 2)
        .reshape([batch, channels, time * 2])
}

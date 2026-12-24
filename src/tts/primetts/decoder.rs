//! The decoder: what the flow leaves for each frame, up to the spectrum of
//! every sub-band at the rate their inverse transforms speak at.

use burn::prelude::*;
use burn::tensor::activation::leaky_relu;
use burn::tensor::ops::PadMode;

use crate::tts::Error;
use crate::tts::layers::{Conv, ConvTranspose};
use crate::tts::stft::IstftConfig;
use crate::tts::weights::Weights;

const PREFIX: &str = "dec";

/// The slope what enters an upsampling or a block's convolution leaks with.
const LEAK: f64 = 0.1;

/// The slope what enters the last convolution leaks with.
const LAST_LEAK: f64 = 0.01;

/// One step up: the features made longer, then the residual blocks whose
/// mean is passed on.
#[derive(Debug)]
struct Step {
    up: ConvTranspose,
    blocks: Vec<Block>,
}

/// A residual block: a dilated convolution and a plain one, over and over.
#[derive(Debug)]
struct Block {
    layers: Vec<(Conv, Conv)>,
}

impl Block {
    fn read(weights: &mut Weights<'_>, prefix: &str, dilations: &[usize]) -> Result<Self, Error> {
        let layers = dilations
            .iter()
            .enumerate()
            .map(|(at, &dilation)| {
                Ok((
                    Conv::same(weights, &format!("{prefix}.convs1.{at}"), dilation)?,
                    Conv::same(weights, &format!("{prefix}.convs2.{at}"), 1)?,
                ))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self { layers })
    }

    fn forward(&self, mut x: Tensor<3>) -> Tensor<3> {
        for (dilated, plain) in &self.layers {
            let inner = dilated.forward(leaky_relu(x.clone(), LEAK));
            x = plain.forward(leaky_relu(inner, LEAK)) + x;
        }
        x
    }
}

#[derive(Debug)]
pub(super) struct Decoder {
    first: Conv,
    steps: Vec<Step>,
    last: Conv,
}

impl Decoder {
    pub(super) fn read(weights: &mut Weights<'_>, config: &IstftConfig) -> Result<Self, Error> {
        let per_step = config.resblock_dilation_sizes.len();
        let steps = config
            .upsample_rates
            .iter()
            .enumerate()
            .map(|(at, &rate)| {
                let blocks = config
                    .resblock_dilation_sizes
                    .iter()
                    .enumerate()
                    .map(|(block, dilations)| {
                        let prefix = format!("{PREFIX}.resblocks.{}", at * per_step + block);
                        Block::read(weights, &prefix, dilations)
                    })
                    .collect::<Result<_, Error>>()?;
                let up = ConvTranspose::stretching(weights, &format!("{PREFIX}.ups.{at}"), rate)?;
                Ok(Step { up, blocks })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self {
            first: Conv::same(weights, &format!("{PREFIX}.conv_pre"), 1)?,
            steps,
            last: Conv::same(weights, &format!("{PREFIX}.subband_conv_post"), 1)?,
        })
    }

    /// `[1, width, frames]` to `[1, channels, steps + 1]`: for each
    /// sub-band in turn, the logarithm of each bin's magnitude and then
    /// what each bin's phase is the sine of, a half turn to one.
    pub(super) fn forward(&self, latent: Tensor<3>) -> Tensor<3> {
        let mut x = self.first.forward(latent);
        for step in &self.steps {
            x = step.up.forward(leaky_relu(x, LEAK));
            let summed = step
                .blocks
                .iter()
                .map(|block| block.forward(x.clone()))
                .reduce(|summed, next| summed + next);
            if let Some(summed) = summed {
                x = summed / step.blocks.len() as f64;
            }
        }
        // One step more than the features have, which the inverse
        // transform then spends: it speaks a hop less than it is given.
        let padded = leaky_relu(x, LAST_LEAK).pad([(1, 0)], PadMode::Reflect);
        self.last.forward(padded)
    }
}

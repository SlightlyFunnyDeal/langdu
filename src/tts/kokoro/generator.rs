//! The vocoder: features at half the frame rate up to a spectrum at the
//! rate the inverse transform speaks at, the excitation's own spectrum
//! added in at each step up.

use burn::prelude::*;
use burn::tensor::activation::leaky_relu;
use burn::tensor::ops::{ConvOptions, PadMode};

use super::adain::AdaIn;
use crate::tts::Error;
use crate::tts::layers::{Conv, ConvTranspose};
use crate::tts::stft::IstftConfig;
use crate::tts::weights::Weights;

const PREFIX: &str = "decoder.module.generator";

/// The slope what enters an upsampling leaks with.
const LEAK: f64 = 0.1;

/// The slope what enters the last convolution leaks with.
const LAST_LEAK: f64 = 0.01;

/// The dilations of the blocks the excitation passes through.
const EXCITATION_DILATIONS: [usize; 3] = [1, 3, 5];

/// A residual block of styled, dilated convolutions between periodic
/// activations.
#[derive(Debug)]
struct SnakeBlock {
    layers: Vec<SnakeLayer>,
}

#[derive(Debug)]
struct SnakeLayer {
    norm1: AdaIn,
    snake1: Snake,
    dilated: Conv,
    norm2: AdaIn,
    snake2: Snake,
    conv: Conv,
}

/// `x + sin²(αx) / α`, an α learned per channel.
#[derive(Debug)]
struct Snake {
    alpha: Tensor<3>,
    inverse: Tensor<3>,
}

impl Snake {
    fn read(weights: &mut Weights<'_>, name: &str) -> Result<Self, Error> {
        let alpha: Tensor<3> = weights.take(name)?;
        Ok(Self {
            inverse: alpha.clone().recip(),
            alpha,
        })
    }

    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let swung = (x.clone() * self.alpha.clone()).sin().square();
        x + swung * self.inverse.clone()
    }
}

impl SnakeBlock {
    fn read(weights: &mut Weights<'_>, prefix: &str, dilations: &[usize]) -> Result<Self, Error> {
        let layers = dilations
            .iter()
            .enumerate()
            .map(|(at, &dilation)| {
                let named = |part: &str| format!("{prefix}.{part}.{at}");
                Ok(SnakeLayer {
                    norm1: AdaIn::read(weights, &named("adain1"))?,
                    snake1: Snake::read(weights, &named("alpha1"))?,
                    dilated: Conv::same(weights, &named("convs1"), dilation)?,
                    norm2: AdaIn::read(weights, &named("adain2"))?,
                    snake2: Snake::read(weights, &named("alpha2"))?,
                    conv: Conv::same(weights, &named("convs2"), 1)?,
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self { layers })
    }

    fn forward(&self, mut x: Tensor<3>, style: &Tensor<2>) -> Tensor<3> {
        for layer in &self.layers {
            let inner = layer
                .snake1
                .forward(layer.norm1.forward(x.clone(), style.clone()));
            let inner = layer.dilated.forward(inner);
            let inner = layer
                .snake2
                .forward(layer.norm2.forward(inner, style.clone()));
            x = layer.conv.forward(inner) + x;
        }
        x
    }
}

/// One step up: the features made longer, the excitation brought to their
/// length and added, and the residual blocks whose mean is passed on.
#[derive(Debug)]
struct Step {
    up: ConvTranspose,
    /// The excitation's spectrum, down to this step's length and width.
    excitation: Conv,
    excited: SnakeBlock,
    blocks: Vec<SnakeBlock>,
}

/// The vocoder, up to the convolution that spells out the spectrum.
#[derive(Debug)]
pub(super) struct Generator {
    steps: Vec<Step>,
    last: Conv,
}

impl Generator {
    pub(super) fn read(weights: &mut Weights<'_>, config: &IstftConfig) -> Result<Self, Error> {
        let rates = &config.upsample_rates;
        let per_step = config.resblock_dilation_sizes.len();
        let steps = (0..rates.len())
            .map(|at| {
                let blocks = config
                    .resblock_dilation_sizes
                    .iter()
                    .enumerate()
                    .map(|(block, dilations)| {
                        let prefix = format!("{PREFIX}.resblocks.{}", at * per_step + block);
                        SnakeBlock::read(weights, &prefix, dilations)
                    })
                    .collect::<Result<_, Error>>()?;
                Ok(Step {
                    up: ConvTranspose::stretching(
                        weights,
                        &format!("{PREFIX}.ups.{at}"),
                        rates[at],
                    )?,
                    excitation: excitation(weights, at, rates[at + 1..].iter().product())?,
                    excited: SnakeBlock::read(
                        weights,
                        &format!("{PREFIX}.noise_res.{at}"),
                        &EXCITATION_DILATIONS,
                    )?,
                    blocks,
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self {
            steps,
            last: Conv::same(weights, &format!("{PREFIX}.conv_post"), 1)?,
        })
    }

    /// `[1, width, 2 * frames]` of features and the excitation's spectrum
    /// to the spectrum spoken: `[1, 2 * bins, frames of the transform]`.
    pub(super) fn forward(
        &self,
        mut x: Tensor<3>,
        style: &Tensor<2>,
        excitation: &Tensor<3>,
    ) -> Tensor<3> {
        let last = self.steps.len() - 1;
        for (at, step) in self.steps.iter().enumerate() {
            let excited = step
                .excited
                .forward(step.excitation.forward(excitation.clone()), style);
            x = step.up.forward(leaky_relu(x, LEAK));
            if at == last {
                // One frame more than the samples divide into, as the
                // centred transform of the excitation has.
                x = x.pad([(1, 0)], PadMode::Reflect);
            }
            x = x + excited;
            let passed = step
                .blocks
                .iter()
                .map(|block| block.forward(x.clone(), style))
                .reduce(|summed, passed| summed + passed)
                .expect("a residual block after every upsampling");
            x = passed / step.blocks.len() as f64;
        }
        self.last.forward(leaky_relu(x, LAST_LEAK))
    }
}

/// The convolution that brings the excitation's spectrum to step `at`,
/// `stride` times shorter than it arrives.
fn excitation(weights: &mut Weights<'_>, at: usize, stride: usize) -> Result<Conv, Error> {
    let padding = if stride > 1 { stride.div_ceil(2) } else { 0 };
    let options = ConvOptions::new([stride], [padding], [1], 1);
    Conv::read(weights, &format!("{PREFIX}.noise_convs.{at}"), options)
}

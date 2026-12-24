//! The convolutional stack that expands dequantized frames into a waveform.
//!
//! Two kinds of stage, in sequence. The `ConvNeXt` stages raise the frame rate
//! while keeping the stream's width; the waveform stages then trade width for
//! length, halving the channels and multiplying the samples until one channel
//! of audio is left.
//!
//! Every convolution here is causal, so a sample depends only on the frames at
//! or before it. Ordinary convolutions get their whole padding on the left;
//! transposed ones instead overshoot on the right and have the overshoot
//! trimmed.

use burn::module::Param;
use burn::nn::conv::{Conv1d, Conv1dConfig, ConvTranspose1d, ConvTranspose1dConfig};
use burn::nn::{LayerNorm, LayerNormConfig, Linear, LinearConfig, PaddingConfig1d};
use burn::prelude::*;
use burn::tensor::activation::gelu;

use crate::tts::config::VocoderConfig;

/// Guards the divisor of a snake activation, whose beta is exponentiated and
/// can reach zero from below.
const SNAKE_FLOOR: f32 = 1e-9;

/// Epsilon of the `ConvNeXt` layer norms. The decoder's half of the
/// configuration states no epsilon of its own.
const LAYER_NORM_EPSILON: f64 = 1e-5;

/// Dilations the residual blocks of one waveform stage run at, which is also
/// how many of them there are.
const RESIDUAL_DILATIONS: [usize; 3] = [1, 3, 9];

/// Kernel of the depthwise, opening, and closing convolutions.
const WIDE_KERNEL: usize = 7;

/// How much wider a `ConvNeXt` block's hidden layer is than its input.
const CONVNEXT_EXPANSION: usize = 4;

/// Amplitude bound of the waveform, which the last convolution can overshoot.
const AMPLITUDE: f32 = 1.0;

/// A convolution padded entirely on the left, so no output position reads an
/// input position after it.
pub(crate) fn causal_conv(
    channels_in: usize,
    channels_out: usize,
    kernel_size: usize,
    dilation: usize,
) -> Conv1dConfig {
    Conv1dConfig::new(channels_in, channels_out, kernel_size)
        .with_dilation(dilation)
        .with_padding(PaddingConfig1d::Explicit((kernel_size - 1) * dilation, 0))
}

/// The snake activation: a periodic ripple added to the identity, with its
/// frequency and depth learned per channel and stored as logarithms.
#[derive(Module, Debug)]
pub struct SnakeBeta {
    alpha: Param<Tensor<1>>,
    beta: Param<Tensor<1>>,
}

impl SnakeBeta {
    fn new(channels: usize, device: &Device) -> Self {
        let zeros = || Param::from_tensor(Tensor::zeros([channels], device));
        Self {
            alpha: zeros(),
            beta: zeros(),
        }
    }

    /// `x + sin²(e^α x) / e^β`, per channel of a `(batch, channels, length)`
    /// stream.
    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let per_channel = |parameter: Tensor<1>| parameter.exp().unsqueeze_dims::<3>(&[0, 2]);

        let ripple = x.clone().mul(per_channel(self.alpha.val())).sin();
        let depth = per_channel(self.beta.val()).add_scalar(SNAKE_FLOOR).recip();
        x.add(ripple.clone().mul(ripple).mul(depth))
    }
}

/// A `ConvNeXt` block: mix along time per channel, then across channels.
#[derive(Module, Debug)]
struct ConvNeXtBlock {
    depthwise: Conv1d,
    norm: LayerNorm,
    expand: Linear,
    contract: Linear,
    gamma: Param<Tensor<1>>,
}

impl ConvNeXtBlock {
    fn new(channels: usize, device: &Device) -> Self {
        Self {
            depthwise: causal_conv(channels, channels, WIDE_KERNEL, 1)
                .with_groups(channels)
                .init(device),
            norm: LayerNormConfig::new(channels)
                .with_epsilon(LAYER_NORM_EPSILON)
                .init(device),
            expand: LinearConfig::new(channels, channels * CONVNEXT_EXPANSION).init(device),
            contract: LinearConfig::new(channels * CONVNEXT_EXPANSION, channels).init(device),
            gamma: Param::from_tensor(Tensor::ones([channels], device)),
        }
    }

    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let channels_last = self.depthwise.forward(x.clone()).swap_dims(1, 2);
        let mixed = self
            .contract
            .forward(gelu(self.expand.forward(self.norm.forward(channels_last))));

        x.add(mixed.mul(self.gamma.val().unsqueeze()).swap_dims(1, 2))
    }
}

/// Doubling the frame rate, then mixing what the interpolation left behind.
#[derive(Module, Debug)]
struct UpsampleStage {
    upsample: ConvTranspose1d,
    refine: ConvNeXtBlock,
}

impl UpsampleStage {
    fn new(channels: usize, ratio: usize, device: &Device) -> Self {
        Self {
            upsample: ConvTranspose1dConfig::new([channels, channels], ratio)
                .with_stride(ratio)
                .init(device),
            refine: ConvNeXtBlock::new(channels, device),
        }
    }

    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        self.refine.forward(self.upsample.forward(x))
    }
}

/// A residual block: two snakes around a dilated convolution, mixed back in
/// through a pointwise one.
#[derive(Module, Debug)]
struct ResidualBlock {
    first: SnakeBeta,
    dilated: Conv1d,
    second: SnakeBeta,
    mix: Conv1d,
}

impl ResidualBlock {
    fn new(channels: usize, dilation: usize, device: &Device) -> Self {
        Self {
            first: SnakeBeta::new(channels, device),
            dilated: causal_conv(channels, channels, WIDE_KERNEL, dilation).init(device),
            second: SnakeBeta::new(channels, device),
            mix: causal_conv(channels, channels, 1, 1).init(device),
        }
    }

    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let widened = self.dilated.forward(self.first.forward(x.clone()));
        x.add(self.mix.forward(self.second.forward(widened)))
    }
}

/// One waveform stage: stretch the stream by `stride`, halving its width, then
/// let three residual blocks fill in the detail at three time scales.
#[derive(Module, Debug)]
struct WaveformStage {
    activation: SnakeBeta,
    upsample: ConvTranspose1d,
    residuals: Vec<ResidualBlock>,
}

impl WaveformStage {
    fn new(channels_in: usize, channels_out: usize, stride: usize, device: &Device) -> Self {
        let kernel_size = stride * 2;
        Self {
            activation: SnakeBeta::new(channels_in, device),
            upsample: ConvTranspose1dConfig::new([channels_in, channels_out], kernel_size)
                .with_stride(stride)
                .init(device),
            residuals: RESIDUAL_DILATIONS
                .iter()
                .map(|&dilation| ResidualBlock::new(channels_out, dilation, device))
                .collect(),
        }
    }

    fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        let stretched = self.upsample.forward(self.activation.forward(x));
        let overhang = self.upsample.kernel_size - self.upsample.stride;
        let [_, _, length] = stretched.dims();

        self.residuals
            .iter()
            .fold(stretched.narrow(2, 0, length - overhang), |x, residual| {
                residual.forward(x)
            })
    }
}

/// The stack from dequantized frames to samples.
#[derive(Module, Debug)]
pub struct Vocoder {
    upsamples: Vec<UpsampleStage>,
    input: Conv1d,
    stages: Vec<WaveformStage>,
    activation: SnakeBeta,
    output: Conv1d,
}

impl VocoderConfig {
    /// Builds the vocoder with uninitialised weights, for a loader to fill.
    #[must_use]
    pub fn vocoder(&self, device: &Device) -> Vocoder {
        let channels = self.channels();
        let narrowest = self.decoder_dim >> self.upsample_rates.len();

        Vocoder {
            upsamples: self
                .upsampling_ratios
                .iter()
                .map(|&ratio| UpsampleStage::new(self.latent_dim, ratio, device))
                .collect(),
            input: causal_conv(self.latent_dim, self.decoder_dim, WIDE_KERNEL, 1).init(device),
            stages: self
                .upsample_rates
                .iter()
                .enumerate()
                .map(|(stage, &stride)| {
                    WaveformStage::new(channels[stage], channels[stage + 1], stride, device)
                })
                .collect(),
            activation: SnakeBeta::new(narrowest, device),
            output: causal_conv(narrowest, 1, WIDE_KERNEL, 1).init(device),
        }
    }
}

impl Vocoder {
    /// Turns `latents`, shaped `(1, latent, frames)`, into the samples they
    /// voice, bounded to `[-1, 1]`.
    #[must_use]
    pub fn forward(&self, latents: Tensor<3>) -> Tensor<1> {
        let raised = self
            .upsamples
            .iter()
            .fold(latents, |x, upsample| upsample.forward(x));
        let widened = self.input.forward(raised);
        let stretched = self
            .stages
            .iter()
            .fold(widened, |x, stage| stage.forward(x));

        self.output
            .forward(self.activation.forward(stretched))
            .clamp(-AMPLITUDE, AMPLITUDE)
            .flatten(0, 2)
    }
}

#[cfg(test)]
mod tests {
    use burn::module::ModuleMapper;

    use super::*;
    use crate::tts::test_support::assert_close;

    fn config() -> VocoderConfig {
        VocoderConfig {
            latent_dim: 4,
            quantizer_dim: 4,
            codebook_size: 8,
            num_quantizers: 2,
            num_semantic_quantizers: 1,
            hidden_size: 4,
            num_hidden_layers: 1,
            num_attention_heads: 2,
            num_key_value_heads: 2,
            head_dim: 2,
            intermediate_size: 8,
            rms_norm_eps: 1e-5,
            rope_theta: 10_000.0,
            sliding_window: 4,
            upsampling_ratios: vec![2],
            upsample_rates: vec![2, 2],
            decoder_dim: 8,
        }
    }

    /// Random weights can push a whole frame past the output clamp, where
    /// quiet and disturbed saturate to the same rail and a movement reads as
    /// exactly zero - hiding what either causality test looks for. A fixed
    /// fill keeps the waveform on the live side of the clamp.
    struct FixedFill;

    impl ModuleMapper for FixedFill {
        fn map_float<const D: usize>(&mut self, param: Param<Tensor<D>>) -> Param<Tensor<D>> {
            param.map(|weights| {
                let dims = weights.dims();
                let count = dims.iter().product::<usize>() as i64;
                Tensor::<1, Int>::arange(0..count, &weights.device())
                    .float()
                    .remainder_scalar(7.0)
                    .mul_scalar(0.02)
                    .sub_scalar(0.06)
                    .reshape(dims)
            })
        }
    }

    fn causal_vocoder(config: &VocoderConfig) -> Vocoder {
        config.vocoder(&Device::flex()).map(&mut FixedFill)
    }

    /// With both parameters at zero the ripple is `sin²(x)` over `e⁰`, so an
    /// input of zero stays zero and one of `π/2` gains exactly one.
    #[test]
    fn the_snake_adds_a_squared_sine_to_its_input() {
        let device = Device::flex();
        let snake = SnakeBeta::new(2, &device);
        let quarter_turn = std::f32::consts::FRAC_PI_2;
        let x = Tensor::<3>::from_floats([[[0.0], [quarter_turn]]], &device);

        let activated = snake.forward(x);

        assert_close(
            activated,
            Tensor::from_floats([[[0.0], [quarter_turn + 1.0]]], &device),
            1e-6,
        );
    }

    /// Alpha and beta are per channel, so a channel's own pair has to be the
    /// one that reaches it.
    #[test]
    fn the_snake_reads_one_parameter_per_channel() {
        let device = Device::flex();
        let mut snake = SnakeBeta::new(2, &device);
        snake.beta = Param::from_tensor(Tensor::from_floats([0.0, 1.0], &device));
        let quarter_turn = std::f32::consts::FRAC_PI_2;
        let x = Tensor::<3>::from_floats([[[quarter_turn], [quarter_turn]]], &device);

        let activated = snake.forward(x);

        assert_close(
            activated,
            Tensor::from_floats(
                [[
                    [quarter_turn + 1.0],
                    [quarter_turn + 1.0 / std::f32::consts::E],
                ]],
                &device,
            ),
            1e-6,
        );
    }

    #[test]
    fn a_frame_becomes_the_configured_number_of_samples() {
        let device = Device::flex();
        let config = config();
        let vocoder = config.vocoder(&device);
        let frames = 3;
        let latents = Tensor::<3>::zeros([1, config.latent_dim, frames], &device);

        let samples = vocoder.forward(latents);

        assert_eq!(config.upsample_factor(), 8);
        assert_eq!(samples.dims(), [frames * config.upsample_factor()]);
    }

    /// Nothing here may look ahead: the samples voicing the frames before the
    /// last cannot move when the last frame does.
    #[test]
    fn a_later_frame_cannot_change_an_earlier_sample() {
        let device = Device::flex();
        let config = config();
        let vocoder = causal_vocoder(&config);
        let frames = 4;
        let quiet = Tensor::<3>::zeros([1, config.latent_dim, frames], &device);
        let disturbed = quiet.clone().slice_assign(
            [0..1, 0..config.latent_dim, frames - 1..frames],
            Tensor::ones([1, config.latent_dim, 1], &device),
        );

        let settled = config.upsample_factor() * (frames - 1);
        let before = vocoder.forward(quiet).narrow(0, 0, settled);
        let after = vocoder.forward(disturbed).narrow(0, 0, settled);

        assert_close(after, before, 1e-6);
    }

    /// The other half of causality: a frame reaching nothing at all would
    /// satisfy the test above just as well.
    #[test]
    fn the_last_frame_does_reach_the_samples_it_voices() {
        let device = Device::flex();
        let config = config();
        let vocoder = causal_vocoder(&config);
        let frames = 4;
        let quiet = Tensor::<3>::zeros([1, config.latent_dim, frames], &device);
        let disturbed = quiet.clone().slice_assign(
            [0..1, 0..config.latent_dim, frames - 1..frames],
            Tensor::ones([1, config.latent_dim, 1], &device),
        );

        let moved = vocoder
            .forward(disturbed)
            .sub(vocoder.forward(quiet))
            .abs()
            .max()
            .into_scalar::<f32>();

        assert!(
            moved > 0.0,
            "the last frame voiced nothing: moved = {moved:e}"
        );
    }
}

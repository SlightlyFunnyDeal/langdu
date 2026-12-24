//! The layers the CPU voices are built from, each holding the tensors it was
//! read with and applied to one utterance at a time.

use burn::prelude::*;
use burn::tensor::activation::{sigmoid, tanh};
use burn::tensor::module::{conv_transpose1d, conv1d, linear};
use burn::tensor::ops::{ConvOptions, ConvTransposeOptions};

use crate::tts::Error;
use crate::tts::weights::Weights;

/// `x` with zero mean and unit variance along `dim`.
pub(in crate::tts) fn standardized<const D: usize>(
    x: Tensor<D>,
    dim: usize,
    epsilon: f64,
) -> Tensor<D> {
    let centered = x.clone() - x.mean_dim(dim);
    let variance = centered.clone().square().mean_dim(dim);
    centered / (variance + epsilon).sqrt()
}

/// A projection with a bias.
#[derive(Debug)]
pub(in crate::tts) struct Linear {
    weight: Tensor<2>,
    bias: Tensor<1>,
}

impl Linear {
    /// Reads `prefix.weight`, stored output-first, and `prefix.bias`.
    pub(in crate::tts) fn read(weights: &mut Weights<'_>, prefix: &str) -> Result<Self, Error> {
        Ok(Self {
            weight: weights.take::<2>(&format!("{prefix}.weight"))?.transpose(),
            bias: weights.take(&format!("{prefix}.bias"))?,
        })
    }

    pub(in crate::tts) fn forward<const D: usize>(&self, x: Tensor<D>) -> Tensor<D> {
        linear(x, self.weight.clone(), Some(self.bias.clone()))
    }
}

/// Normalization over the channels of `[1, time, channels]`, with a scale
/// and a shift learned per channel.
#[derive(Debug)]
pub(in crate::tts) struct LayerNorm {
    scale: Tensor<3>,
    shift: Tensor<3>,
    epsilon: f64,
}

impl LayerNorm {
    /// Reads the scale and the shift under the names each norm gives them.
    pub(in crate::tts) fn read(
        weights: &mut Weights<'_>,
        scale: &str,
        shift: &str,
        epsilon: f64,
    ) -> Result<Self, Error> {
        Ok(Self {
            scale: weights.take::<1>(scale)?.unsqueeze(),
            shift: weights.take::<1>(shift)?.unsqueeze(),
            epsilon,
        })
    }

    pub(in crate::tts) fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        standardized(x, 2, self.epsilon) * self.scale.clone() + self.shift.clone()
    }
}

/// A convolution over time.
#[derive(Debug)]
pub(in crate::tts) struct Conv {
    kernel: Tensor<3>,
    bias: Option<Tensor<1>>,
    options: ConvOptions<1>,
}

impl Conv {
    /// Reads the kernel under `prefix` and its bias where it has one.
    pub(in crate::tts) fn read(
        weights: &mut Weights<'_>,
        prefix: &str,
        options: ConvOptions<1>,
    ) -> Result<Self, Error> {
        Ok(Self {
            kernel: weights.kernel(prefix)?,
            bias: weights.optional(&format!("{prefix}.bias"))?,
            options,
        })
    }

    /// A convolution that keeps its input's length: stride one, padded by
    /// half of what its kernel spans at `dilation`.
    pub(in crate::tts) fn same(
        weights: &mut Weights<'_>,
        prefix: &str,
        dilation: usize,
    ) -> Result<Self, Error> {
        let kernel = weights.kernel(prefix)?;
        let [_, _, taps] = kernel.dims();
        Ok(Self {
            kernel,
            bias: weights.optional(&format!("{prefix}.bias"))?,
            options: ConvOptions::new([1], [(taps - 1) * dilation / 2], [dilation], 1),
        })
    }

    /// Channels out and channels in.
    pub(in crate::tts) fn channels(&self) -> [usize; 2] {
        let [out, within, _] = self.kernel.dims();
        [out, within]
    }

    pub(in crate::tts) fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        conv1d(
            x,
            self.kernel.clone(),
            self.bias.clone(),
            self.options.clone(),
        )
    }
}

/// A transposed convolution over time.
#[derive(Debug)]
pub(in crate::tts) struct ConvTranspose {
    kernel: Tensor<3>,
    bias: Tensor<1>,
    options: ConvTransposeOptions<1>,
}

impl ConvTranspose {
    /// Reads the kernel under `prefix` and its bias.
    pub(in crate::tts) fn read(
        weights: &mut Weights<'_>,
        prefix: &str,
        options: ConvTransposeOptions<1>,
    ) -> Result<Self, Error> {
        Ok(Self {
            kernel: weights.kernel(prefix)?,
            bias: weights.take(&format!("{prefix}.bias"))?,
            options,
        })
    }

    /// A transposed convolution that leaves its input `rate` times as
    /// long, padded by half of what its kernel spans past that.
    pub(in crate::tts) fn stretching(
        weights: &mut Weights<'_>,
        prefix: &str,
        rate: usize,
    ) -> Result<Self, Error> {
        let kernel = weights.kernel(prefix)?;
        let [_, _, taps] = kernel.dims();
        Ok(Self {
            kernel,
            bias: weights.take(&format!("{prefix}.bias"))?,
            options: ConvTransposeOptions::new([rate], [(taps - rate) / 2], [0], [1], 1),
        })
    }

    pub(in crate::tts) fn forward(&self, x: Tensor<3>) -> Tensor<3> {
        conv_transpose1d(
            x,
            self.kernel.clone(),
            Some(self.bias.clone()),
            self.options.clone(),
        )
    }
}

/// One direction of an LSTM, its gates stacked as the checkpoint has them:
/// input, forget, candidate, output.
#[derive(Debug)]
struct Direction {
    /// From a step's input to its gates, both biases added once.
    driven: Linear,
    /// From the last hidden state to the gates.
    recurrent: Tensor<2>,
}

impl Direction {
    fn read(weights: &mut Weights<'_>, prefix: &str, suffix: &str) -> Result<Self, Error> {
        let named = |part: &str| format!("{prefix}.{part}_l0{suffix}");
        let bias: Tensor<1> = weights.take(&named("bias_ih"))?;
        Ok(Self {
            driven: Linear {
                weight: weights.take::<2>(&named("weight_ih"))?.transpose(),
                bias: bias + weights.take(&named("bias_hh"))?,
            },
            recurrent: weights.take::<2>(&named("weight_hh"))?.transpose(),
        })
    }

    /// The hidden state after each step of `[1, steps, width]`, in the
    /// order the steps came in whichever way they were read.
    fn run(&self, steps: Tensor<3>, is_reversed: bool) -> Tensor<3> {
        let [_, length, _] = steps.dims();
        let [width, _] = self.recurrent.dims();
        let device = steps.device();
        let driven = self.driven.forward(steps);
        let mut hidden = Tensor::<2>::zeros([1, width], &device);
        let mut cell = Tensor::<2>::zeros([1, width], &device);
        let mut states = Vec::with_capacity(length);
        for step in 0..length {
            let at = if is_reversed { length - 1 - step } else { step };
            let gates = driven.clone().narrow(1, at, 1).squeeze_dim::<2>(1)
                + hidden.matmul(self.recurrent.clone());
            let mut gates = gates.split(width, 1).into_iter();
            let mut gate = || gates.next().expect("a gate for each of the four");
            let (input, forget, candidate, output) = (gate(), gate(), gate(), gate());
            cell = sigmoid(forget) * cell + sigmoid(input) * tanh(candidate);
            hidden = sigmoid(output) * tanh(cell.clone());
            states.push(hidden.clone());
        }
        if is_reversed {
            states.reverse();
        }
        Tensor::stack(states, 1)
    }
}

/// A one-layer LSTM read in both directions, the two joined.
#[derive(Debug)]
pub(in crate::tts) struct BiLstm {
    onward: Direction,
    backward: Direction,
}

impl BiLstm {
    /// Reads the eight tensors a bidirectional layer is stored as.
    pub(in crate::tts) fn read(weights: &mut Weights<'_>, prefix: &str) -> Result<Self, Error> {
        Ok(Self {
            onward: Direction::read(weights, prefix, "")?,
            backward: Direction::read(weights, prefix, "_reverse")?,
        })
    }

    /// `[1, steps, width]` to `[1, steps, 2 * hidden]`.
    pub(in crate::tts) fn forward(&self, steps: Tensor<3>) -> Tensor<3> {
        Tensor::cat(
            vec![
                self.onward.run(steps.clone(), false),
                self.backward.run(steps, true),
            ],
            2,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A direction no input or state reaches, so each gate is its bias.
    fn biased(gates: [f32; 4], device: &Device) -> Direction {
        Direction {
            driven: Linear {
                weight: Tensor::zeros([1, 4], device),
                bias: Tensor::from_floats(gates, device),
            },
            recurrent: Tensor::zeros([1, 4], device),
        }
    }

    fn sigmoid_of(x: f32) -> f32 {
        1.0 / (1.0 + (-x).exp())
    }

    #[test]
    fn the_gates_are_read_input_forget_candidate_output() {
        let device = Device::flex();
        let [input, forget, candidate, output] = [0.3, -0.7, 1.1, 0.5];
        let direction = biased([input, forget, candidate, output], &device);

        let states = direction.run(Tensor::zeros([1, 2, 1], &device), false);

        let fed = sigmoid_of(input) * candidate.tanh();
        let first = sigmoid_of(output) * fed.tanh();
        let second = sigmoid_of(output) * (sigmoid_of(forget) * fed + fed).tanh();
        let states = states.into_data();
        let states = states.as_slice::<f32>().expect("f32 data");
        assert!(
            (states[0] - first).abs() < 1e-6,
            "{} is not {first}",
            states[0]
        );
        assert!(
            (states[1] - second).abs() < 1e-6,
            "{} is not {second}",
            states[1]
        );
    }

    #[test]
    fn a_direction_read_backwards_answers_in_the_order_it_was_asked() {
        let device = Device::flex();
        let direction = biased([0.3, -0.7, 1.1, 0.5], &device);
        let steps = Tensor::zeros([1, 3, 1], &device);

        let onward = direction.run(steps.clone(), false).into_data();
        let backward = direction.run(steps, true).into_data();

        let onward = onward.as_slice::<f32>().expect("f32 data");
        let backward = backward.as_slice::<f32>().expect("f32 data");
        assert_eq!(backward, [onward[2], onward[1], onward[0]]);
    }
}

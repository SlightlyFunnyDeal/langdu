//! The short-time Fourier transform the CPU voices speak through, and
//! Kokoro reads its excitation through: the textbook pair, a periodic Hann
//! window over frames centred on their sample.

use std::f64::consts::TAU;

use burn::prelude::*;
use burn::tensor::module::{conv_transpose1d, conv1d};
use burn::tensor::ops::{ConvOptions, ConvTransposeOptions, PadMode};
use serde::Deserialize;

/// What the window's overlapped square is kept clear of zero by.
const EPSILON: f64 = 1e-11;

/// A vocoder that speaks through the inverse transform: what of its shape
/// the kernels do not say.
#[derive(Debug, Clone, Deserialize)]
pub(in crate::tts) struct IstftConfig {
    /// How many times longer each upsampling leaves what it is given.
    pub(in crate::tts) upsample_rates: Vec<usize>,
    /// The dilations of each residual block after an upsampling, one list
    /// per block.
    pub(in crate::tts) resblock_dilation_sizes: Vec<Vec<usize>>,
    /// Samples a frame of the spectrum spans.
    #[serde(rename = "gen_istft_n_fft")]
    pub(in crate::tts) n_fft: usize,
    /// Samples between one frame of the spectrum and the next.
    #[serde(rename = "gen_istft_hop_size")]
    pub(in crate::tts) hop: usize,
}

impl IstftConfig {
    /// Samples spoken for each step of what the vocoder is given.
    pub(in crate::tts) fn samples_per_step(&self) -> usize {
        self.upsample_rates.iter().product::<usize>() * self.hop
    }
}

/// The transform at one frame length and hop.
#[derive(Debug)]
pub(in crate::tts) struct Stft {
    /// `[2 * bins, 1, n_fft]`: each bin's real part, then each imaginary.
    analysis: Tensor<3>,
    /// The same shape, back from the two parts to a windowed frame.
    synthesis: Tensor<3>,
    /// `[1, 1, n_fft]`: the window squared.
    overlap: Tensor<3>,
    n_fft: usize,
    hop: usize,
}

impl Stft {
    pub(in crate::tts) fn new(n_fft: usize, hop: usize, device: &Device) -> Self {
        let bins = n_fft / 2 + 1;
        let window: Vec<f64> = (0..n_fft)
            .map(|at| 0.5 - 0.5 * (TAU * at as f64 / n_fft as f64).cos())
            .collect();
        let wave = |bin: usize, at: usize| TAU * (bin * at % n_fft) as f64 / n_fft as f64;
        // A real signal's bins between the first and the last each stand
        // for two of the full transform's.
        let weight = |bin: usize| {
            if bin == 0 || bin == n_fft / 2 {
                1.0
            } else {
                2.0
            }
        };
        let mut analysis = Vec::with_capacity(2 * bins * n_fft);
        let mut synthesis = Vec::with_capacity(2 * bins * n_fft);
        for part in [f64::cos, |angle: f64| -angle.sin()] {
            for bin in 0..bins {
                for (at, window) in window.iter().enumerate() {
                    let part = part(wave(bin, at)) * window;
                    analysis.push(part as f32);
                    synthesis.push((part * weight(bin) / n_fft as f64) as f32);
                }
            }
        }
        let squared: Vec<f32> = window
            .iter()
            .map(|window| (window * window) as f32)
            .collect();
        let kernel = |values: Vec<f32>, rows: usize| {
            Tensor::<1>::from_floats(values.as_slice(), device).reshape([rows, 1, n_fft])
        };
        Self {
            analysis: kernel(analysis, 2 * bins),
            synthesis: kernel(synthesis, 2 * bins),
            overlap: kernel(squared, 1),
            n_fft,
            hop,
        }
    }

    /// `[1, samples]` to `[1, 2 * bins, samples / hop + 1]`: each bin's
    /// magnitude, then each bin's phase.
    pub(in crate::tts) fn forward(&self, samples: Tensor<2>) -> Tensor<3> {
        let half = self.n_fft / 2;
        let padded = samples
            .unsqueeze_dim::<3>(1)
            .pad([(half, half)], PadMode::Reflect);
        let parts = conv1d(
            padded,
            self.analysis.clone(),
            None,
            ConvOptions::new([self.hop], [0], [1], 1),
        );
        let [real, imaginary] = halves(parts);
        let magnitude = (real.clone().square() + imaginary.clone().square()).sqrt();
        Tensor::cat(vec![magnitude, imaginary.atan2(real)], 1)
    }

    /// `[1, bins, frames]` of magnitude and of phase to the
    /// `(frames - 1) * hop` samples they are the transform of.
    pub(in crate::tts) fn inverse(&self, magnitude: Tensor<3>, phase: Tensor<3>) -> Tensor<1> {
        let [_, _, frames] = magnitude.dims();
        let parts = Tensor::cat(
            vec![
                magnitude.clone() * phase.clone().cos(),
                magnitude * phase.sin(),
            ],
            1,
        );
        let hopping = || ConvTransposeOptions::new([self.hop], [0], [0], [1], 1);
        let summed = conv_transpose1d(parts, self.synthesis.clone(), None, hopping());
        let windowed = conv_transpose1d(
            Tensor::ones([1, 1, frames], &self.overlap.device()),
            self.overlap.clone(),
            None,
            hopping(),
        );
        let [_, _, length] = summed.dims();
        (summed / windowed.clamp_min(EPSILON))
            .narrow(2, self.n_fft / 2, length - self.n_fft)
            .reshape([-1])
    }

    /// The samples Kokoro's last convolution spells out: the first half of
    /// its channels the logarithm of each bin's magnitude, the second what
    /// each bin's phase is the sine of. `PrimeTTS` counts that sine in half
    /// turns, so it calls [`inverse`](Self::inverse) itself.
    pub(in crate::tts) fn spoken(&self, spelled: Tensor<3>) -> Tensor<1> {
        let [magnitude, phase] = halves(spelled);
        self.inverse(magnitude.exp(), phase.sin())
    }
}

/// The two halves of `[1, channels, time]`'s channels.
pub(in crate::tts) fn halves(x: Tensor<3>) -> [Tensor<3>; 2] {
    let [_, channels, _] = x.dims();
    let half = channels / 2;
    [x.clone().narrow(1, 0, half), x.narrow(1, half, half)]
}

#[cfg(test)]
mod tests {
    use safetensors::SafeTensors;

    use super::*;

    const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/activations-kokoro.safetensors");
    const N_FFT: usize = 20;
    const HOP: usize = 5;

    /// How far the forward transform may sit from the export's, and the
    /// samples from numpy's inverse, relative to their size. The worst
    /// measured is the inverse, at 1.8e-7.
    const TOLERANCE: f32 = 1e-5;

    fn recorded(name: &str, device: &Device) -> (Tensor<1>, Vec<usize>) {
        let fixture = SafeTensors::deserialize(FIXTURE).expect("a readable fixture");
        let view = fixture.tensor(name).expect("a recorded tensor");
        let (chunks, _) = view.data().as_chunks::<4>();
        let values: Vec<f32> = chunks
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect();
        (
            Tensor::from_floats(values.as_slice(), device),
            view.shape().to_vec(),
        )
    }

    /// The root mean square of the difference, over that of `expected`.
    fn apart<const D: usize>(actual: Tensor<D>, expected: Tensor<D>) -> f32 {
        let size = expected.clone().square().sum().sqrt();
        ((actual - expected).square().sum().sqrt() / size).into_scalar()
    }

    /// Magnitudes and phases as real and imaginary parts, which do not
    /// jump where a phase passes from one end of its range to the other.
    fn parts(transformed: Tensor<3>) -> Tensor<3> {
        let [magnitude, phase] = halves(transformed);
        Tensor::cat(
            vec![
                magnitude.clone() * phase.clone().cos(),
                magnitude * phase.sin(),
            ],
            1,
        )
    }

    #[test]
    fn the_forward_transform_is_the_export_s_between_its_ends() {
        let device = Device::flex();
        let (source, _) = recorded("source", &device);
        let (expected, shape) = recorded("source_stft", &device);
        let [rows, frames] = [shape[0], shape[1]];
        // The export pads with the sample at each end where upstream, and
        // this, reflect about it: the frames that reach the padding differ.
        let padded = N_FFT / 2 / HOP;
        let between =
            |transformed: Tensor<3>| parts(transformed).narrow(2, padded, frames - 2 * padded);

        let transformed = Stft::new(N_FFT, HOP, &device).forward(source.unsqueeze());

        assert_eq!(transformed.dims(), [1, rows, frames]);
        let differing = apart(
            between(transformed),
            between(expected.reshape([1, rows, frames])),
        );
        assert!(differing <= TOLERANCE, "{differing} apart");
    }

    #[test]
    fn the_ends_are_padded_by_reflection() {
        let device = Device::flex();
        let (source, _) = recorded("source", &device);

        let transformed = Stft::new(N_FFT, HOP, &device).forward(source.unsqueeze());

        // The frame centred on the first sample reads the same both ways,
        // which leaves its transform no imaginary part.
        let [_, imaginary] = halves(parts(transformed).narrow(2, 0, 1));
        let largest = imaginary.abs().max().into_scalar::<f32>();
        assert!(largest < 1e-6, "an imaginary part of {largest}");
    }

    #[test]
    fn the_inverse_is_the_textbook_one() {
        let device = Device::flex();
        let (spelled, shape) = recorded("last_conv", &device);
        let (expected, _) = recorded("audio", &device);

        let spoken =
            Stft::new(N_FFT, HOP, &device).spoken(spelled.reshape([1, shape[0], shape[1]]));

        let differing = apart(spoken, expected);
        assert!(differing <= TOLERANCE, "{differing} apart");
    }

    #[test]
    fn a_waveform_comes_back_from_its_transform() {
        let device = Device::flex();
        let (source, _) = recorded("source", &device);
        let stft = Stft::new(N_FFT, HOP, &device);

        let [magnitude, phase] = halves(stft.forward(source.clone().unsqueeze()));
        let returned = stft.inverse(magnitude, phase);

        let differing = apart(returned, source);
        assert!(differing <= TOLERANCE, "{differing} apart");
    }
}

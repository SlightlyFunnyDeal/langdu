//! From the spectra of the sub-bands to samples: each band's inverse
//! transform, then the filter bank that puts the bands back at the full
//! rate, each in its own part of the spectrum.

use std::f64::consts::PI;

use burn::prelude::*;
use burn::tensor::module::conv1d;
use burn::tensor::ops::ConvOptions;

use crate::tts::stft::{Stft, halves};

/// The prototype low-pass every band's filter is a shift of: its length
/// less one, where it cuts off as a fraction of the half rate, and the
/// shape of its Kaiser window.
const TAPS: usize = 62;
const CUTOFF: f64 = 0.15;
const BETA: f64 = 9.0;

#[derive(Debug)]
pub(super) struct Bank {
    stft: Stft,
    /// `[1, bands, TAPS + 1]`.
    filters: Tensor<3>,
    bands: usize,
}

impl Bank {
    pub(super) fn new(stft: Stft, bands: usize, device: &Device) -> Self {
        let filters: Vec<f32> = filters(bands).into_iter().map(|tap| tap as f32).collect();
        Self {
            stft,
            filters: Tensor::<1>::from_floats(filters.as_slice(), device).reshape([
                1,
                bands,
                TAPS + 1,
            ]),
            bands,
        }
    }

    /// The samples the decoder's last convolution spells out.
    pub(super) fn spoken(&self, spelled: Tensor<3>) -> Tensor<1> {
        let [_, channels, _] = spelled.dims();
        let per_band = channels / self.bands;
        let heard = (0..self.bands)
            .map(|band| {
                let own = spelled.clone().narrow(1, band * per_band, per_band);
                let [magnitude, phase] = halves(own);
                self.stft.inverse(magnitude.exp(), phase.sin() * PI)
            })
            .collect();
        let heard: Tensor<2> = Tensor::stack(heard, 0);
        let [_, length] = heard.dims();
        // Each band's sample, then nothing until its next: the full rate,
        // and louder by as much as the gaps take away.
        let gaps = Tensor::zeros([self.bands, length, self.bands - 1], &heard.device());
        let stuffed = Tensor::cat(
            vec![heard.unsqueeze_dim::<3>(2) * self.bands as f64, gaps],
            2,
        )
        .reshape([1, self.bands, length * self.bands]);
        let centred = ConvOptions::new([1], [TAPS / 2], [1], 1);
        conv1d(stuffed, self.filters.clone(), None, centred).reshape([-1])
    }
}

/// Every band's synthesis filter, one after the other: the prototype,
/// shifted to the band's part of the spectrum by a cosine.
fn filters(bands: usize) -> Vec<f64> {
    let prototype = prototype();
    let centre = (TAPS as f64 - 1.0) / 2.0;
    (0..bands)
        .flat_map(|band| {
            let turn = (2 * band + 1) as f64 * PI / (2 * bands) as f64;
            let lead = if band % 2 == 0 { PI / 4.0 } else { -PI / 4.0 };
            prototype
                .iter()
                .enumerate()
                .map(move |(at, tap)| 2.0 * tap * (turn * (at as f64 - centre) - lead).cos())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A sinc cut off at [`CUTOFF`] under a Kaiser window.
fn prototype() -> Vec<f64> {
    let half = TAPS as f64 / 2.0;
    (0..=TAPS)
        .map(|at| {
            let from_centre = at as f64 - half;
            let sinc = if from_centre == 0.0 {
                CUTOFF
            } else {
                (PI * CUTOFF * from_centre).sin() / (PI * from_centre)
            };
            let across = from_centre / half;
            sinc * bessel(BETA * (1.0 - across * across).sqrt()) / bessel(BETA)
        })
        .collect()
}

/// The modified Bessel function of the first kind and order zero, by its
/// series, summed until a term no longer changes it.
fn bessel(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let mut at = 1.0;
    while term > sum * f64::EPSILON {
        term *= (x / (2.0 * at)).powi(2);
        sum += term;
        at += 1.0;
    }
    sum
}

#[cfg(test)]
mod tests {
    use safetensors::SafeTensors;

    use super::*;

    const FIXTURE: &[u8] =
        include_bytes!("../../../tests/fixtures/activations-primetts.safetensors");
    const BANDS: usize = 4;
    const N_FFT: usize = 16;
    const HOP: usize = 4;

    /// How far a tap may sit from the export's, which holds them in `f32`.
    const TAP_TOLERANCE: f64 = 1e-7;

    /// How far the samples may sit from the export's, as the root mean
    /// square of the difference over that of the samples.
    const TOLERANCE: f32 = 1e-4;

    fn recorded(name: &str) -> (Vec<f32>, Vec<usize>) {
        let fixture = SafeTensors::deserialize(FIXTURE).expect("a fixture");
        let view = fixture.tensor(name).expect("a recorded tensor");
        let (chunks, _) = view.data().as_chunks::<4>();
        let floats = chunks
            .iter()
            .map(|four| f32::from_le_bytes(*four))
            .collect();
        (floats, view.shape().to_vec())
    }

    #[test]
    fn the_filters_are_the_exports() {
        let (expected, _) = recorded("filter");
        let filters = filters(BANDS);

        assert_eq!(filters.len(), expected.len());
        for (at, (ours, theirs)) in filters.iter().zip(&expected).enumerate() {
            assert!(
                (ours - f64::from(*theirs)).abs() < TAP_TOLERANCE,
                "tap {at} is {ours}, not {theirs}"
            );
        }
    }

    #[test]
    fn a_spectrum_is_spoken_as_the_export_speaks_it() {
        let device = Device::flex();
        let bank = Bank::new(Stft::new(N_FFT, HOP, &device), BANDS, &device);
        let (spelled, shape) = recorded("short.last_conv");
        let (expected, _) = recorded("short.samples");
        let spelled =
            Tensor::<1>::from_floats(spelled.as_slice(), &device).reshape([1, shape[0], shape[1]]);

        let spoken = bank.spoken(spelled).into_data();

        let spoken = spoken.as_slice::<f32>().expect("f32 data");
        assert_eq!(spoken.len(), expected.len());
        let between: f32 = spoken
            .iter()
            .zip(&expected)
            .map(|(ours, theirs)| (ours - theirs).powi(2))
            .sum();
        let within: f32 = expected.iter().map(|sample| sample * sample).sum();
        let apart = (between / within).sqrt();
        assert!(
            apart < TOLERANCE,
            "the samples are {apart} from the export's"
        );
    }
}

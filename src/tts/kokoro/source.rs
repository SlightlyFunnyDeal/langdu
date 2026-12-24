//! What the vocoder is excited with: a sine for the pitch and each of its
//! harmonics where the voice is voiced, noise where it is not, mixed down
//! to one waveform.
//!
//! The phase is summed in double precision. Upstream sums it in single,
//! and by the end of a long sentence its top harmonic has drifted from
//! the pitch it was given.

use std::f64::consts::TAU;

use burn::prelude::*;

use crate::tts::Error;
use crate::tts::weights::Weights;

const PREFIX: &str = "decoder.module.generator.m_source.l_linear";

/// Samples a second, which a pitch in hertz is a fraction of a cycle by.
const SAMPLE_RATE: f64 = super::Kokoro::SAMPLE_RATE as f64;

/// How loud each sine is before the mix.
const SINE_AMPLITUDE: f64 = 0.1;

/// How loud the noise beside a voiced sine is.
const VOICED_NOISE: f64 = 0.003;

/// How loud the noise is where there is no pitch to sing.
const UNVOICED_NOISE: f64 = SINE_AMPLITUDE / 3.0;

/// The pitch in hertz above which a value is voiced.
const VOICED_ABOVE: f32 = 10.0;

/// The mix the harmonics are brought down to one waveform by.
#[derive(Debug)]
pub(super) struct Source {
    /// One weight per harmonic, the pitch itself first.
    mix: Vec<f64>,
    bias: f64,
    /// Samples spoken for each value of the pitch.
    held: usize,
}

impl Source {
    pub(super) fn read(weights: &mut Weights<'_>, held: usize) -> Result<Self, Error> {
        let mix = weights.take::<2>(&format!("{PREFIX}.weight"))?.into_data();
        let bias = weights.take::<1>(&format!("{PREFIX}.bias"))?.into_data();
        let floats = |read: &TensorData| -> Vec<f64> {
            let read = read.as_slice::<f32>().expect("f32 data");
            read.iter().copied().map(f64::from).collect()
        };
        Ok(Self {
            mix: floats(&mix),
            bias: floats(&bias)[0],
            held,
        })
    }

    /// The excitation for `pitch`, every value of it held for as many
    /// samples as the vocoder speaks for one, with a draw of `noise` for
    /// each harmonic of each sample.
    pub(super) fn excite(&self, pitch: &[f32], mut noise: impl FnMut() -> f64) -> Vec<f32> {
        let phases = self.phases(pitch);
        let last = pitch.len().saturating_sub(1);
        let harmonics = self.mix.len();
        let mut samples = Vec::with_capacity(pitch.len() * self.held);
        for (at, &hertz) in pitch.iter().enumerate() {
            let (amplitude, loudness) = if hertz > VOICED_ABOVE {
                (SINE_AMPLITUDE, VOICED_NOISE)
            } else {
                (0.0, UNVOICED_NOISE)
            };
            for within in 0..self.held {
                // Where this sample sits between two values of the pitch,
                // each taken to be at the middle of the samples it is held for.
                let placed = ((within as f64 + 0.5) / self.held as f64 + at as f64 - 0.5)
                    .clamp(0.0, last as f64);
                let left = placed as usize;
                let right = (left + 1).min(last);
                let along = placed - left as f64;
                let mixed: f64 = (0..harmonics)
                    .map(|harmonic| {
                        let before = phases[left * harmonics + harmonic];
                        let after = phases[right * harmonics + harmonic];
                        let phase = before + (after - before) * along;
                        self.mix[harmonic] * (amplitude * phase.sin() + loudness * noise())
                    })
                    .sum();
                samples.push((mixed + self.bias).tanh() as f32);
            }
        }
        samples
    }

    /// The phase each harmonic has reached by each value of the pitch, in
    /// radians, row-major by value.
    fn phases(&self, pitch: &[f32]) -> Vec<f64> {
        let harmonics = self.mix.len();
        let mut turned = vec![0.0; harmonics];
        let mut phases = Vec::with_capacity(pitch.len() * harmonics);
        for &hertz in pitch {
            for (harmonic, turned) in turned.iter_mut().enumerate() {
                let cycles = f64::from(hertz) * (harmonic + 1) as f64 / SAMPLE_RATE;
                *turned += cycles.rem_euclid(1.0);
                phases.push(*turned * TAU * self.held as f64);
            }
        }
        phases
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD: usize = 300;

    fn fundamental_only() -> Source {
        Source {
            mix: vec![1.0],
            bias: 0.0,
            held: HELD,
        }
    }

    #[test]
    fn a_steady_pitch_turns_through_its_hertz_between_the_middles_of_its_ends() {
        let hertz = 200.0;
        let values = 40;
        let seconds_between = (values - 1) as f64 * HELD as f64 / SAMPLE_RATE;

        let samples = fundamental_only().excite(&vec![hertz; values], || 0.0);

        let risings = samples
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count();
        assert_eq!(samples.len(), values * HELD);
        assert!(risings.abs_diff((f64::from(hertz) * seconds_between) as usize) <= 1);
    }

    #[test]
    fn what_has_no_pitch_is_noise_alone() {
        let silent = fundamental_only().excite(&[0.0; 2], || 0.0);
        let hissing = fundamental_only().excite(&[0.0; 2], || 1.0);

        assert!(silent.iter().all(|&sample| sample == 0.0));
        assert!(
            hissing
                .iter()
                .all(|&sample| (f64::from(sample) - UNVOICED_NOISE.tanh()).abs() < 1e-6)
        );
    }
}

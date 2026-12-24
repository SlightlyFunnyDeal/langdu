//! A voice that speaks at 16kHz, at the 24kHz a clip is kept at.
//!
//! Three samples for every two: each placed where it falls between the
//! ones given, by a windowed sinc that passes what the voice made and adds
//! nothing above it. Beside the codec's doubling rather than in a
//! resampling crate, for the one more ratio a voice has needed.

use std::f32::consts::PI;

/// Samples made for every [`GIVEN`] of them.
const MADE: usize = 3;
const GIVEN: usize = 2;

/// How far the sinc reaches either side of the sample it places, in the
/// samples given. Sixteen puts what mirrors a 7kHz tone, at 9kHz, fifty
/// decibels under it.
const REACH: usize = 16;

/// `samples` at three halves of their rate.
#[must_use]
pub fn raised(samples: &[f32]) -> Vec<f32> {
    let weights = weights();
    (0..samples.len() * MADE / GIVEN)
        .map(|at| {
            let (before, phase) = (at * GIVEN / MADE, at * GIVEN % MADE);
            let taps = weights[phase].iter();
            let whole = (before + 1)
                .checked_sub(REACH)
                .and_then(|from| samples.get(from..from + 2 * REACH));
            if let Some(reached) = whole {
                return reached
                    .iter()
                    .zip(taps)
                    .map(|(given, tap)| given * tap)
                    .sum();
            }
            // Within reach of either end, where what is past it is silence.
            taps.enumerate()
                .filter_map(|(tap, weight)| {
                    let given = (before + 1 + tap).checked_sub(REACH)?;
                    Some(samples.get(given)? * weight)
                })
                .sum()
        })
        .collect()
}

/// What each sample in reach is weighed by, for each of the places a made
/// sample can fall between two given ones: a sinc under a Hamming window,
/// scaled to sum to one so a level passage stays at its level.
fn weights() -> [[f32; 2 * REACH]; MADE] {
    let mut weights = [[0.0; 2 * REACH]; MADE];
    for (phase, taps) in weights.iter_mut().enumerate() {
        let past = phase as f32 / MADE as f32;
        for (tap, weight) in taps.iter_mut().enumerate() {
            let offset = past + (REACH - 1) as f32 - tap as f32;
            let sinc = if offset == 0.0 {
                1.0
            } else {
                (PI * offset).sin() / (PI * offset)
            };
            *weight = sinc * (0.54 + 0.46 * (PI * offset / REACH as f32).cos());
        }
        let total: f32 = taps.iter().sum();
        for weight in taps.iter_mut() {
            *weight /= total;
        }
    }
    weights
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::raised;

    const GIVEN_RATE: f32 = 16_000.0;
    const MADE_RATE: f32 = 24_000.0;

    fn tone(hertz: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|at| 0.5 * (TAU * hertz * at as f32 / GIVEN_RATE).sin())
            .collect()
    }

    /// How loud `samples` are at `hertz`, away from their ends.
    fn level(samples: &[f32], hertz: f32) -> f32 {
        let middle = &samples[samples.len() / 4..3 * samples.len() / 4];
        let (mut real, mut imaginary) = (0.0, 0.0);
        for (at, sample) in middle.iter().enumerate() {
            let turned = TAU * hertz * at as f32 / MADE_RATE;
            real += sample * turned.cos();
            imaginary += sample * turned.sin();
        }
        2.0 * real.hypot(imaginary) / middle.len() as f32
    }

    #[test]
    fn three_samples_are_made_of_every_two_and_the_given_ones_kept() {
        let given = tone(440.0, 1_000);

        let made = raised(&given);

        assert_eq!(made.len(), 1_500);
        for (at, sample) in given.iter().enumerate().step_by(2) {
            assert!((made[at / 2 * 3] - sample).abs() < 1e-6, "sample {at}");
        }
    }

    #[test]
    fn a_tone_comes_through_at_its_level_and_nothing_is_added_above_it() {
        for hertz in [200.0, 1_000.0, 5_000.0, 7_000.0] {
            let made = raised(&tone(hertz, 16_000));

            let through = level(&made, hertz);
            let mirrored = level(&made, GIVEN_RATE - hertz);
            assert!((through - 0.5).abs() < 0.01, "{hertz}Hz at {through}");
            assert!(mirrored < 0.5 * 0.005, "{hertz}Hz mirrored at {mirrored}");
        }
    }

    #[test]
    fn a_level_passage_stays_level_and_the_ends_fall_to_silence() {
        let made = raised(&[0.25; 400]);

        assert!(
            made[100..500]
                .iter()
                .all(|sample| (sample - 0.25).abs() < 1e-4)
        );
        assert!(made.iter().all(|sample| (-0.01..0.3).contains(sample)));
        assert_eq!(raised(&[]), [] as [f32; 0]);
    }
}

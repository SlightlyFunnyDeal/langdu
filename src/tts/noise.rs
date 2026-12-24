//! The noise a CPU voice speaks from, the same every time a sentence is said.

use std::f64::consts::TAU;

/// What a voice draws its noise from, so a sentence is the same samples
/// every time it is said.
pub(in crate::tts) const NOISE_SEED: u64 = 0x6c61_6e67_6475;

/// Draws from a normal distribution, the same ones for the same seed.
#[derive(Debug)]
pub(in crate::tts) struct Noise(u64);

impl Noise {
    pub(in crate::tts) const fn seeded(seed: u64) -> Self {
        Self(seed)
    }

    /// A value uniform in `(0, 1]`, by the `SplitMix64` step.
    fn uniform(&mut self) -> f64 {
        const INCREMENT: u64 = 0x9E37_79B9_7F4A_7C15;
        const FIRST_MIX: u64 = 0xBF58_476D_1CE4_E5B9;
        const SECOND_MIX: u64 = 0x94D0_49BB_1331_11EB;
        /// The bits of a `u64` a double's fraction keeps.
        const KEPT_BITS: u32 = 53;

        self.0 = self.0.wrapping_add(INCREMENT);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(FIRST_MIX);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(SECOND_MIX);
        mixed ^= mixed >> 31;
        ((mixed >> (u64::BITS - KEPT_BITS)) + 1) as f64 / (1_u64 << KEPT_BITS) as f64
    }

    /// One draw, by the Box-Muller transform.
    pub(in crate::tts) fn draw(&mut self) -> f64 {
        (-2.0 * self.uniform().ln()).sqrt() * (TAU * self.uniform()).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_is_normal_and_the_same_for_the_same_seed() {
        let count = 100_000;
        let mut noise = Noise::seeded(7);
        let drawn: Vec<f64> = (0..count).map(|_| noise.draw()).collect();

        let mean = drawn.iter().sum::<f64>() / f64::from(count);
        let variance =
            drawn.iter().map(|draw| (draw - mean).powi(2)).sum::<f64>() / f64::from(count);
        assert!(mean.abs() < 0.02, "the mean is {mean}");
        assert!((variance - 1.0).abs() < 0.02, "the variance is {variance}");
        assert!((Noise::seeded(7).draw() - drawn[0]).abs() < f64::EPSILON);
    }
}

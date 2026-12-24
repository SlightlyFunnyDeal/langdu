//! Rotary position embedding, in the layout the checkpoint's weights expect.
//!
//! burn's `RotaryEncoding` rotates each adjacent pair of elements. Qwen3
//! rotates the two halves of a head against each other, which is a different
//! function of the same weights, so this is not the built-in under a
//! different name.

use burn::prelude::*;

/// Precomputed cosines and sines, one row per position.
#[derive(Debug, Clone)]
pub struct Rotary {
    cos: Tensor<2>,
    sin: Tensor<2>,
}

impl Rotary {
    /// Precomputes the table for `max_positions` positions of `head_dim`
    /// width.
    ///
    /// # Panics
    ///
    /// Panics if `head_dim` is odd, which leaves the two halves unequal.
    #[must_use]
    pub fn new(head_dim: usize, max_positions: usize, theta: f64, device: &Device) -> Self {
        assert_eq!(head_dim % 2, 0, "head_dim {head_dim} is not even");
        let half = head_dim / 2;

        let inverse: Vec<f32> = (0..half)
            .map(|index| 1.0 / (theta.powf(index as f64 / half as f64) as f32))
            .collect();
        let inverse = Tensor::<1>::from_floats(inverse.as_slice(), device).unsqueeze_dim::<2>(0);

        let positions: Vec<f32> = (0..max_positions).map(|position| position as f32).collect();
        let positions =
            Tensor::<1>::from_floats(positions.as_slice(), device).unsqueeze_dim::<2>(1);

        let angles = positions.mul(inverse);
        let cos = angles.clone().cos();
        let sin = angles.sin();

        Self {
            cos: Tensor::cat(vec![cos.clone(), cos], 1),
            sin: Tensor::cat(vec![sin.clone(), sin], 1),
        }
    }

    /// Rotates `x`, shaped `(batch, heads, seq, head_dim)`, as though its
    /// first row sat at position `start`.
    ///
    /// # Panics
    ///
    /// Panics if `start + seq` runs past the precomputed table.
    #[must_use]
    pub fn apply(&self, x: Tensor<4>, start: usize) -> Tensor<4> {
        let [_, _, seq_len, head_dim] = x.dims();
        let half = head_dim / 2;

        let cos = self
            .cos
            .clone()
            .narrow(0, start, seq_len)
            .unsqueeze_dims::<4>(&[0, 1]);
        let sin = self
            .sin
            .clone()
            .narrow(0, start, seq_len)
            .unsqueeze_dims::<4>(&[0, 1]);

        let leading = x.clone().narrow(3, 0, half);
        let trailing = x.clone().narrow(3, half, half);
        let rotated = Tensor::cat(vec![trailing.neg(), leading], 3);

        x.mul(cos).add(rotated.mul(sin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::test_support::assert_close;

    #[test]
    fn position_zero_leaves_the_input_alone() {
        let device = Device::flex();
        let rotary = Rotary::new(4, 8, 10_000.0, &device);
        let x = Tensor::<4>::from_floats([[[[1.0, 2.0, 3.0, 4.0]]]], &device);

        let rotated = rotary.apply(x.clone(), 0);

        assert_close(rotated, x, 1e-6);
    }

    #[test]
    fn rotation_preserves_the_norm_of_each_half_pair() {
        let device = Device::flex();
        let rotary = Rotary::new(4, 8, 10_000.0, &device);
        let x = Tensor::<4>::from_floats([[[[1.0, 2.0, 3.0, 4.0]]]], &device);

        let rotated = rotary.apply(x.clone(), 5);

        let before: f32 = x.powf_scalar(2.0).sum().into_scalar();
        let after: f32 = rotated.powf_scalar(2.0).sum().into_scalar();
        assert!((before - after).abs() < 1e-4, "{before} became {after}");
    }

    /// The half-split layout pairs element `i` with element `i + half`, where
    /// burn's built-in pairs `2i` with `2i + 1`. A table whose first
    /// frequency is 1 rotates the first pair by exactly `start` radians, so
    /// the two layouts disagree observably.
    #[test]
    fn rotation_pairs_the_halves_not_the_neighbours() {
        let device = Device::flex();
        let rotary = Rotary::new(4, 8, 10_000.0, &device);
        let x = Tensor::<4>::from_floats([[[[1.0, 0.0, 0.0, 0.0]]]], &device);

        let rotated = rotary.apply(x, 1).into_data();
        let values = rotated.as_slice::<f32>().expect("f32 data");

        let (cos_one, sin_one) = (1.0_f32.cos(), 1.0_f32.sin());
        assert!((values[0] - cos_one).abs() < 1e-6, "{values:?}");
        assert!((values[2] - sin_one).abs() < 1e-6, "{values:?}");
        assert!(values[1].abs() < 1e-6, "{values:?}");
    }
}

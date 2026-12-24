//! The comparisons the tests make. The shapes they shrink the real checkpoint
//! to are [`crate::tts::fixture`]'s.

use burn::prelude::*;

/// Asserts two tensors agree elementwise, reporting the worst element rather
/// than the first.
///
/// # Panics
///
/// Panics if the shapes differ, or if any pair differs by more than
/// `tolerance`.
pub fn assert_close<const D: usize>(actual: Tensor<D>, expected: Tensor<D>, tolerance: f32) {
    assert_eq!(actual.dims(), expected.dims(), "shapes differ");

    let actual = actual.into_data();
    let expected = expected.into_data();
    let actual = actual.as_slice::<f32>().expect("f32 data");
    let expected = expected.as_slice::<f32>().expect("f32 data");

    let worst = actual
        .iter()
        .zip(expected)
        .map(|(left, right)| (left - right).abs())
        .fold(0.0_f32, f32::max);

    assert!(worst <= tolerance, "worst element differs by {worst}");
}

//! The frames an utterance is spoken over, each by what is said in it.

use burn::prelude::*;

/// The phoneme each frame belongs to: every index, held for as many frames
/// as its phoneme lasts.
pub(in crate::tts) fn frames_of(durations: &[usize], device: &Device) -> Tensor<1, Int> {
    let phonemes: Vec<i32> = durations
        .iter()
        .enumerate()
        .flat_map(|(phoneme, &frames)| std::iter::repeat_n(phoneme as i32, frames))
        .collect();
    Tensor::from_ints(phonemes.as_slice(), device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_phoneme_is_held_for_the_frames_it_lasts() {
        let frames = frames_of(&[2, 1, 3], &Device::flex()).into_data();

        assert_eq!(
            frames.as_slice::<i32>().expect("int data"),
            [0, 0, 1, 2, 2, 2]
        );
    }
}

//! The rows of a batch: how long each may speak, and what each spoke, cut
//! out of what the batch did.

use burn::prelude::*;

use crate::tts::error::Error;
use crate::tts::prompt::PromptBatch;

/// Frames to allow a sentence per character of it, and the fixed allowance
/// beside that.
///
/// Measured on the checkpoint: a 130-character sentence read for 379 frames
/// and a 7-character one for 31, which is a slope of 2.83 frames a character
/// over an overhead of 11. What is set here is twice that slope, so the
/// budget is what a sentence cannot honestly exceed rather than what it is
/// expected to take.
///
/// The point is not the room a sentence uses but the room one that never
/// ends would: the talker occasionally fails to end an utterance, and the
/// library's own default lets it run to 2048 frames — 164 seconds of audio,
/// and a cache to match, for a sentence of seven characters.
const FRAMES_PER_CHARACTER: usize = 6;
const FRAME_HEADROOM: usize = 64;

/// The frames a sentence's own length allows it.
#[must_use]
pub(super) fn frames_for(sentence: &str) -> usize {
    sentence
        .chars()
        .count()
        .saturating_mul(FRAMES_PER_CHARACTER)
        .saturating_add(FRAME_HEADROOM)
}

/// A batch laid out to be spoken.
pub(super) struct Asked {
    /// Every sentence, across both channels.
    pub(super) prompts: PromptBatch,
    /// The frames each row may draw before it is cut off.
    pub(super) caps: Vec<usize>,
}

/// The rows a generation pass ends with: what each spoke, undecoded.
///
/// They are carried out of the loop rather than decoded inside it, because
/// the loop's caches are alive until it returns and the last row to end is
/// by construction the longest — so decoding it there is the batch's whole
/// cache plus its widest waveform, at once, which is what exhausts a card.
pub(super) type Outstanding = Vec<(usize, Result<Tensor<2, Int>, Error>)>;

/// Stops each named row that was still speaking, and yields the grid it
/// spoke.
///
/// The frames are laid out once for however many rows stop together, since
/// each row is a slice of the same accumulated tensor and most calls stop
/// no row at all.
pub(super) fn stop(
    stopping: impl Iterator<Item = usize>,
    speaking: &mut [bool],
    frames: &[Tensor<3, Int>],
) -> Outstanding {
    let stopping: Vec<usize> = stopping.filter(|row| speaking[*row]).collect();
    if stopping.is_empty() {
        return Vec::new();
    }

    let spoken = (!frames.is_empty()).then(|| Tensor::cat(frames.to_vec(), 1));
    stopping
        .into_iter()
        .map(|row| {
            speaking[row] = false;
            let spoken = spoken
                .clone()
                .map(|spoken| grid(spoken, row))
                .ok_or(Error::Silent);
            (row, spoken)
        })
        .collect()
}

/// One row of what the batch spoke, as the grid a decoder reads, shaped
/// `(codebooks, frames)`.
fn grid(spoken: Tensor<3, Int>, row: usize) -> Tensor<2, Int> {
    let [_, frames, codebooks] = spoken.dims();

    spoken
        .narrow(0, row, 1)
        .reshape([frames, codebooks])
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::{FRAMES_PER_CHARACTER, frames_for};

    /// The measured reading is 2.83 frames a character over an overhead of
    /// 11, and a budget under that would cut sentences short.
    #[test]
    fn the_frame_budget_clears_what_a_sentence_measured() {
        for (sentence, measured) in [("今天天氣很好。", 31), (&"字".repeat(130), 379)] {
            let allowed = frames_for(sentence);
            assert!(
                allowed >= measured * 2,
                "{} characters read for {measured} frames and is allowed {allowed}",
                sentence.chars().count()
            );
        }
    }

    /// A ceiling that does not grow with the words allows a sentence of seven
    /// characters what one of a hundred needs.
    #[test]
    fn a_short_sentence_is_allowed_fewer_frames_than_a_long_one() {
        let short = frames_for("今天天氣很好。");
        let long = frames_for(&"字".repeat(130));

        assert!(short < long, "{short} is not fewer than {long}");
        assert_eq!(long - short, (130 - 7) * FRAMES_PER_CHARACTER);
    }
}

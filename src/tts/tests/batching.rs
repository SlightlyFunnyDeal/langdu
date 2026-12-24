//! A batch of sentences against the same sentences spoken alone.
//!
//! Run as a group of its own, never beside the other gated tests: a
//! binary's tests run in parallel, and each of these holds a whole voice —
//! both checkpoints, some 4.6GB — while it runs. Beside the parity fixtures,
//! which hold voices of their own, the machine runs out of memory rather
//! than out of patience.

use super::support::{load_voice, speaking};
use burn::prelude::Tensor;

/// Frames these sentences fit in several times over, none of them being
/// long: what is measured here is the batch rather than the cap.
const FRAMES: usize = 256;

/// What two runs of the same deterministic decode may differ by. Samples are
/// bounded to `[-1, 1]`, and nothing here sums over layers, so this is far
/// looser than anything a leak between rows would produce.
const TOLERANCE: f32 = 1e-5;

fn samples(audio: Tensor<1>) -> Vec<f32> {
    audio
        .into_data()
        .as_slice::<f32>()
        .expect("f32 data")
        .to_vec()
}

/// The claim batching rests on, against the real checkpoint rather than
/// noise: a sentence spoken among others must say exactly what it says
/// alone.
///
/// Three sentences of three different lengths, so two of the rows are padded
/// and none of them ends where the others do — which is also what makes this
/// the check that one row ending leaves the others speaking. Nothing is
/// sampled, so any difference is the batch leaking between its rows: padding
/// a query could attend, a rotation off by the padding, or a cache the mask
/// lets one row see into. Comparing the samples rather than the tokens
/// compares both, since decoding a grid is deterministic.
#[test]
#[ignore = "needs the downloaded model"]
fn every_row_of_a_batch_says_what_it_says_alone() {
    let voice = load_voice();
    let sentences = ["好。", "今天天氣很好。", "今天天氣很好，我們去公園走走。"];

    let alone: Vec<Vec<f32>> = sentences
        .iter()
        .map(|sentence| samples(voice.say(sentence, &speaking(FRAMES)).expect("it speaks")))
        .collect();

    let mut batched = vec![Vec::new(); sentences.len()];
    let mut answered = Vec::new();
    voice
        .say_each(
            &sentences,
            &speaking(FRAMES),
            |row, audio| {
                answered.push(row);
                batched[row] = samples(audio.expect("the row speaks"));
            },
            || true,
        )
        .expect("the batch speaks");

    answered.sort_unstable();
    assert_eq!(
        answered,
        (0..sentences.len()).collect::<Vec<_>>(),
        "every sentence is answered for exactly once"
    );
    for (row, sentence) in sentences.iter().enumerate() {
        assert_eq!(
            batched[row].len(),
            alone[row].len(),
            "{sentence} spoke for {} samples in a batch and {} alone",
            batched[row].len(),
            alone[row].len()
        );
        let worst = batched[row]
            .iter()
            .zip(&alone[row])
            .map(|(batched, alone)| (batched - alone).abs())
            .fold(0.0_f32, f32::max);
        assert!(worst <= TOLERANCE, "{sentence} differs by {worst}");
    }
}

//! Choosing a token from the score a model gives every one of them.
//!
//! Every step happens on the device. A sentence is two thousand frames and a
//! frame is sixteen tokens, so reading a vocabulary back to choose from it in
//! ordinary Rust would be thirty thousand transfers, each a stall waiting on
//! the device. What leaves the device is the chosen token, and only when the
//! caller asks.

use burn::prelude::*;
use burn::tensor::Distribution;
use burn::tensor::IndexingUpdateOp;
use burn::tensor::activation::softmax;

use crate::tts::Error;

/// A uniform draw is clamped away from zero before its logarithm is taken.
const SMALLEST_DRAW: f32 = 1e-9;

/// How a token is drawn from one distribution.
#[derive(Debug, Clone, Copy)]
pub struct Filters {
    /// Flattens the distribution above one and sharpens it below. Zero draws
    /// the likeliest token rather than sampling at all.
    pub temperature: f64,
    /// How many of the likeliest tokens to consider. Zero, or more than the
    /// vocabulary holds, considers every one.
    pub top_k: usize,
    /// How much of the probability mass to consider, likeliest first. One
    /// considers all of it, and zero the likeliest token alone.
    pub top_p: f64,
}

impl Filters {
    /// Takes the likeliest token every time, which is what a run being
    /// comparable against another implementation's needs.
    #[must_use]
    pub const fn greedy() -> Self {
        Self {
            temperature: 0.0,
            top_k: 0,
            top_p: 1.0,
        }
    }

    /// Draws one token for each row of `logits`, shaped `(batch, vocab)`.
    ///
    /// The token stays on the device, shaped `(batch, 1)`. Only the `top_k`
    /// likeliest are put in order, which a graphics card does in one
    /// reduction: it has no sort, and burn sorts a whole row by reading it
    /// back to the host. A whole row is sorted only for a nucleus with no k.
    #[must_use]
    pub fn draw(&self, logits: Tensor<2>) -> Tensor<2, Int> {
        if self.temperature <= 0.0 || self.top_p <= 0.0 {
            return logits.argmax(1);
        }
        let scaled = logits.div_scalar(self.temperature);
        let [_, vocab] = scaled.dims();
        let k = match self.top_k {
            0 => vocab,
            k => k.min(vocab),
        };
        if k == vocab && self.top_p >= 1.0 {
            return perturbed(scaled).argmax(1);
        }

        let (ordered, tokens) = if k == vocab {
            scaled.sort_descending_with_indices(1)
        } else {
            scaled.topk_with_indices(k, 1)
        };
        let place = perturbed(nucleus(ordered, self.top_p)).argmax(1);
        tokens.gather(1, place)
    }
}

/// How an utterance is generated.
#[derive(Debug, Clone, Copy)]
pub struct Sampling {
    /// How the talker draws each frame's first codec group.
    pub talker: Filters,
    /// How the code predictor draws each of a frame's remaining groups.
    pub groups: Filters,
    /// Divides the score of a token already spoken, or multiplies it where
    /// that score is negative. One leaves every score alone.
    pub repetition_penalty: f64,
    /// The most frames any utterance may run to. One that never ends is
    /// usually cut sooner, at what its sentence's length allows.
    pub max_frames: usize,
    /// Seeds the device's generator. Without one a run is unrepeatable,
    /// which is the point everywhere except in a test.
    ///
    /// A device's generator is one generator, shared by every model running
    /// on it, so seeding makes a run repeatable only when it is the only one
    /// drawing from that device.
    pub seed: Option<u64>,
}

impl Sampling {
    /// Takes the likeliest token at every choice, in both models.
    #[must_use]
    #[cfg(test)]
    pub fn greedy() -> Self {
        Self {
            talker: Filters::greedy(),
            groups: Filters::greedy(),
            ..Self::default()
        }
    }
}

impl Default for Sampling {
    /// The tuning of the implementation this was ported from.
    fn default() -> Self {
        Self {
            talker: Filters {
                temperature: 0.9,
                top_k: 50,
                top_p: 1.0,
            },
            groups: Filters {
                temperature: 1.0,
                top_k: 50,
                top_p: 0.8,
            },
            repetition_penalty: 1.05,
            max_frames: 2048,
            seed: None,
        }
    }
}

/// The scores added to a talker's logits to forbid the control tokens.
///
/// The talker's vocabulary is the codebook it draws sound from followed by
/// control tokens it must not speak, so `sound` — the codebook's size — is
/// where the tokens that voice nothing begin. `spared` is the one control
/// token generation needs: the token that ends the utterance, which the
/// talker has to be able to reach.
#[must_use]
pub(crate) fn suppression(vocab: usize, sound: usize, spared: u32, device: &Device) -> Tensor<2> {
    let mut scores = vec![0.0_f32; vocab];
    for (token, score) in scores.iter_mut().enumerate().skip(sound) {
        if token as u32 != spared {
            *score = f32::NEG_INFINITY;
        }
    }
    Tensor::<1>::from_floats(scores.as_slice(), device).reshape([1, vocab])
}

/// Discourages the tokens `spoken` counts from being spoken again.
///
/// `spoken` is a `(1, vocab)` tally, and a penalty above one pushes every
/// token it has counted towards being less likely — which for a negative
/// score means growing it, not shrinking it. A penalty of one is the identity
/// and leaves every score where it was.
#[must_use]
pub(crate) fn penalise(logits: Tensor<2>, spoken: &Tensor<2>, penalty: f64) -> Tensor<2> {
    let discouraged = logits.clone().div_scalar(penalty).mask_where(
        logits.clone().lower_elem(0.0),
        logits.clone().mul_scalar(penalty),
    );

    logits.mask_where(spoken.clone().greater_elem(0.0), discouraged)
}

/// Marks the tokens in `chosen` as spoken.
///
/// What the penalty reads is whether a token has been spoken at all, so a
/// token spoken twice is no more discouraged than one spoken once.
#[must_use]
pub(crate) fn record(spoken: Tensor<2>, chosen: Tensor<2, Int>) -> Tensor<2> {
    let ones = Tensor::ones(chosen.dims(), &spoken.device());
    spoken.scatter(1, chosen, ones, IndexingUpdateOp::Add)
}

/// Forbids every score of `ordered`, likeliest first, past the one that
/// carries the mass over `p`. No mass is ahead of the likeliest, so any `p`
/// above zero keeps it.
fn nucleus(ordered: Tensor<2>, p: f64) -> Tensor<2> {
    if p >= 1.0 {
        return ordered;
    }

    let mass = softmax(ordered.clone(), 1);
    let ahead = mass.clone().cumsum(1).sub(mass);
    ordered.mask_fill(ahead.greater_equal_elem(p), f32::NEG_INFINITY)
}

/// Adds Gumbel noise, which turns taking the likeliest into drawing from the
/// distribution the scores describe — without a softmax, a running sum, or a
/// journey back from the device.
fn perturbed(logits: Tensor<2>) -> Tensor<2> {
    let uniform = Tensor::random(
        logits.shape(),
        Distribution::Uniform(0.0, 1.0),
        &logits.device(),
    )
    .clamp_min(SMALLEST_DRAW);
    logits.add(uniform.log().neg().log().neg())
}

/// Brings a batch's chosen tokens back from the device, one per row.
///
/// This is a generation loop's only readback: whether a row has just ended
/// its turn decides whether it is still being generated for.
pub(crate) fn read_back(tokens: Tensor<2, Int>) -> Result<Vec<u32>, Error> {
    let read = tokens
        .try_into_data()
        .map_err(|source| Error::Device(format!("{source:?}")))?;

    Ok(read
        .as_slice::<i32>()
        .map_err(|source| Error::Device(format!("{source:?}")))?
        .iter()
        .map(|token| *token as u32)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logits(scores: [f32; 4]) -> Tensor<2> {
        Tensor::from_floats([scores], &Device::flex())
    }

    fn scores(tensor: Tensor<2>) -> Vec<f32> {
        tensor
            .into_data()
            .as_slice::<f32>()
            .expect("f32 data")
            .to_vec()
    }

    fn token(chosen: Tensor<2, Int>) -> u32 {
        read_back(chosen).expect("a token")[0]
    }

    /// Everything the codebook can voice is left alone, everything past it is
    /// forbidden, and the token that ends the utterance is reachable in spite
    /// of sitting among the forbidden ones.
    #[test]
    fn suppression_forbids_what_voices_nothing_and_spares_the_one_that_ends() {
        let (sound, vocab) = (4, 8);
        let mask = scores(suppression(vocab, sound, 6, &Device::flex()));

        assert_eq!(mask[..sound], [0.0; 4]);
        assert_eq!(
            mask[sound..],
            [f32::NEG_INFINITY, f32::NEG_INFINITY, 0.0, f32::NEG_INFINITY]
        );
    }

    #[test]
    fn the_penalty_shrinks_a_spoken_score_and_grows_a_negative_one() {
        let spoken = Tensor::<2>::from_floats([[1.0, 0.0, 1.0, 0.0]], &Device::flex());

        let penalised = scores(penalise(logits([2.0, 2.0, -2.0, -2.0]), &spoken, 2.0));

        assert_eq!(penalised, [1.0, 2.0, -4.0, -2.0]);
    }

    #[test]
    fn a_penalty_of_one_leaves_every_score_alone() {
        let spoken = Tensor::<2>::from_floats([[1.0, 1.0, 1.0, 1.0]], &Device::flex());

        let penalised = scores(penalise(logits([2.0, 1.0, -2.0, -1.0]), &spoken, 1.0));

        assert_eq!(penalised, [2.0, 1.0, -2.0, -1.0]);
    }

    #[test]
    fn recording_marks_each_token_it_is_given_and_leaves_the_rest() {
        let device = Device::flex();
        let spoken = Tensor::<2>::zeros([1, 4], &device);
        let chosen = Tensor::<2, Int>::from_ints([[2]], &device);

        let once = record(spoken, chosen.clone());
        let twice = record(once.clone(), chosen);

        let spoken_in = |marks: Vec<f32>| marks.iter().map(|mark| *mark > 0.0).collect::<Vec<_>>();
        assert_eq!(spoken_in(scores(once)), [false, false, true, false]);
        assert_eq!(spoken_in(scores(twice)), [false, false, true, false]);
    }

    /// The mass ahead of each token, likeliest first, is 0, .506, .813, .999;
    /// a nucleus of .8 therefore reaches the second token and stops.
    #[test]
    fn the_nucleus_keeps_the_token_that_carries_the_mass_over_the_threshold() {
        let narrowed = scores(nucleus(logits([1.0, 0.5, 0.0, -5.0]), 0.8));

        assert_eq!(narrowed, [1.0, 0.5, f32::NEG_INFINITY, f32::NEG_INFINITY]);
    }

    #[test]
    fn a_wider_nucleus_keeps_more_of_them() {
        let narrowed = scores(nucleus(logits([1.0, 0.5, 0.0, -5.0]), 0.9));

        assert_eq!(narrowed, [1.0, 0.5, 0.0, f32::NEG_INFINITY]);
    }

    #[test]
    fn greedy_takes_the_likeliest() {
        let chosen = Filters::greedy().draw(logits([1.0, 3.0, 2.0, 0.0]));

        assert_eq!(token(chosen), 1);
    }

    /// Whatever the draw, it lands inside what the filters left.
    #[test]
    fn a_draw_never_lands_on_a_forbidden_token() {
        let filters = Filters {
            temperature: 1.0,
            top_k: 2,
            top_p: 1.0,
        };

        for _ in 0..64 {
            let chosen = token(filters.draw(logits([1.0, 3.0, 2.0, 0.0])));
            assert!(chosen == 1 || chosen == 2, "{chosen} was forbidden");
        }
    }

    /// A graphics card finds the k likeliest with a reduction of its own, not
    /// the host's sort, and a draw leans on them coming likeliest first, each
    /// beside its token.
    #[test]
    #[ignore = "needs a graphics device"]
    fn a_graphics_device_puts_the_k_likeliest_in_order() {
        const VOCAB: usize = 3072;
        const K: usize = 50;
        let device = Device::wgpu(DeviceKind::DefaultDevice);
        // Every place of the row once, shuffled, so that no two scores tie.
        let row: Vec<f32> = (0..VOCAB)
            .map(|token| ((token * 1237) % VOCAB) as f32 / 100.0)
            .collect();
        let logits = Tensor::<1>::from_floats(row.as_slice(), &device).reshape([1, VOCAB]);

        let (ordered, tokens) = logits.clone().topk_with_indices(K, 1);
        let tokens = read_back(tokens).expect("the k likeliest");
        let mut sorted = row.clone();
        sorted.sort_by(|a, b| b.total_cmp(a));
        assert_eq!(scores(ordered), sorted[..K]);
        let named: Vec<f32> = tokens.iter().map(|&t| row[t as usize]).collect();
        assert_eq!(named, sorted[..K]);

        // The likeliest carries about .025 of the k's mass, so a nucleus of
        // .01 holds it alone.
        for (top_k, top_p) in [(1, 1.0), (K, 0.01)] {
            let filters = Filters {
                temperature: 1.0,
                top_k,
                top_p,
            };
            assert_eq!(token(filters.draw(logits.clone())), tokens[0], "k {top_k}");
        }
    }

    /// With no k, a k, or one past the vocabulary, a nucleus of no mass, or of
    /// less than the .29 the likeliest token carries, leaves it alone to be
    /// drawn, however close the others score.
    #[test]
    fn a_narrow_nucleus_draws_the_likeliest_every_time() {
        for (top_k, top_p) in [(0, 0.0), (0, 0.1), (3, 0.0), (3, 0.1), (9, 0.1)] {
            let filters = Filters {
                temperature: 1.0,
                top_k,
                top_p,
            };

            for _ in 0..64 {
                let chosen = token(filters.draw(logits([1.0, 1.2, 1.1, 0.9])));
                assert_eq!(chosen, 1, "k {top_k}, p {top_p} drew {chosen}");
            }
        }
    }
}

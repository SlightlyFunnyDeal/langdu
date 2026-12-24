//! A clip played faster or slower at its own pitch.
//!
//! WSOLA - waveform-similarity overlap-add. The clip is cut into frames that
//! overlap by half and laid down again a fixed hop apart, read from the
//! input at that hop times the speed. Read from exactly there, a frame's
//! waveform would land out of phase with the one before it and the pitch
//! would buzz, so each frame is read instead from wherever, within a few
//! milliseconds of there, it best continues what has already been laid
//! down.

use std::f32::consts::TAU;

/// A frame, in seconds: long enough to hold two periods of the lowest
/// voice, short enough that a syllable is many frames.
const FRAME_SECONDS: f32 = 0.030;

/// How far either side of its place a frame may be read from, in seconds:
/// a period of the lowest voice, so some alignment always lies within it.
const TOLERANCE_SECONDS: f32 = 0.010;

/// Every how many samples the alignment is scored at: a speech frame
/// matches as well on every other sample, at half the cost.
const SCORE_STRIDE: usize = 2;

/// Every how many offsets the alignment is first looked for, before the
/// best of those is refined among its neighbours: far below a voice's
/// period, so the best is never stepped over.
const SEARCH_STRIDE: usize = 4;

/// `samples`, at `rate` samples a second, played at `speed` times as fast
/// without its pitch moving: exactly `round(len / speed)` samples long, so
/// what it lasts is what the clip lasted divided by the speed.
///
/// A speed of one, or one that is not a finite positive number, answers
/// the samples as they are, without a copy.
#[must_use]
pub fn stretch(samples: Vec<f32>, rate: u32, speed: f32) -> Vec<f32> {
    if !(speed.is_finite() && speed > 0.0) || (speed - 1.0).abs() < f32::EPSILON {
        return samples;
    }
    let length = (samples.len() as f64 / f64::from(speed)).round() as usize;
    let frame = to_samples(FRAME_SECONDS, rate).max(2) & !1;
    let tolerance = to_samples(TOLERANCE_SECONDS, rate);
    Wsola::new(&samples, frame, tolerance, speed).run(length)
}

/// `seconds` of a clip at `rate`, in samples.
fn to_samples(seconds: f32, rate: u32) -> usize {
    (seconds * rate as f32).round() as usize
}

/// One stretch under way: the input, the window each frame is weighed by,
/// and the hops it is read and laid down at.
struct Wsola<'a> {
    input: &'a [f32],
    window: Vec<f32>,
    /// How far apart frames are laid down: half a frame.
    hop: usize,
    /// How far apart they are read, before alignment.
    read_hop: f32,
    tolerance: usize,
}

impl<'a> Wsola<'a> {
    fn new(input: &'a [f32], frame: usize, tolerance: usize, speed: f32) -> Self {
        let hop = frame / 2;
        Self {
            input,
            window: hann(frame),
            hop,
            read_hop: hop as f32 * speed,
            tolerance,
        }
    }

    /// Lays the frames down until `length` samples are covered. Each sample
    /// is what the frames over it say, weighed by their windows and divided
    /// by the weight, so the ends - where fewer frames overlap - are as loud
    /// as the middle, and no sample leaves the range of the input.
    fn run(&self, length: usize) -> Vec<f32> {
        let frame = self.window.len();
        let mut sum = vec![0.0f32; length + frame];
        let mut weight = vec![0.0f32; length + frame];
        let mut previous: Option<usize> = None;
        for (index, out) in (0..length).step_by(self.hop).enumerate() {
            let nominal = (index as f32 * self.read_hop).round() as usize;
            let from = previous.map_or(nominal, |previous| self.aligned(nominal, previous));
            for (at, window) in self.window.iter().enumerate() {
                sum[out + at] += window * self.sample(from + at);
                weight[out + at] += window;
            }
            previous = Some(from);
        }
        sum.truncate(length);
        for (sample, weight) in sum.iter_mut().zip(&weight) {
            if *weight > f32::EPSILON {
                *sample /= weight;
            }
        }
        sum
    }

    /// Where near `nominal` a frame best continues the one read from
    /// `previous`: what follows `previous` by a hop is what would have been
    /// laid down next had the clip not been stretched, so the frame most
    /// like it joins without a seam.
    fn aligned(&self, nominal: usize, previous: usize) -> usize {
        let follows = previous + self.hop;
        let lowest = nominal.saturating_sub(self.tolerance);
        let coarse = (lowest..=nominal + self.tolerance).step_by(SEARCH_STRIDE);
        let near = self.likeliest(follows, coarse).unwrap_or(nominal);
        let fine = near.saturating_sub(SEARCH_STRIDE - 1)..near + SEARCH_STRIDE;
        self.likeliest(follows, fine).unwrap_or(near)
    }

    /// Which of `candidates` is most like what follows `follows`.
    fn likeliest(&self, follows: usize, candidates: impl Iterator<Item = usize>) -> Option<usize> {
        candidates
            .map(|candidate| (candidate, self.likeness(follows, candidate)))
            .max_by(|(_, one), (_, other)| one.total_cmp(other))
            .map(|(candidate, _)| candidate)
    }

    /// How alike the half-frames at `one` and `other` are: their
    /// cross-correlation over the half that overlaps what is laid down,
    /// divided by how loud `other` is - so a louder stretch of speech is
    /// not taken for a better match, which would drag the pitch.
    fn likeness(&self, one: usize, other: usize) -> f32 {
        let (mut shared, mut loudness) = (0.0f32, 0.0f32);
        for at in (0..self.hop).step_by(SCORE_STRIDE) {
            let candidate = self.sample(other + at);
            shared += self.sample(one + at) * candidate;
            loudness += candidate * candidate;
        }
        shared / loudness.sqrt().max(f32::EPSILON)
    }

    /// The input at `at`, silent past its end.
    fn sample(&self, at: usize) -> f32 {
        self.input.get(at).copied().unwrap_or(0.0)
    }
}

/// A periodic Hann window of `frame` samples, which at half a frame's
/// overlap sums to one.
fn hann(frame: usize) -> Vec<f32> {
    (0..frame)
        .map(|at| 0.5 - 0.5 * (TAU * at as f32 / frame as f32).cos())
        .collect()
}

#[cfg(test)]
mod tests;

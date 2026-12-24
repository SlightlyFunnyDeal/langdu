//! What a stretch keeps: the length it is asked for, the pitch it was
//! given, and the range a sample may hold.

use std::f32::consts::TAU;

use super::stretch;

/// The rate the voices speak at.
const RATE: u32 = 24_000;

/// The speeds a reader can choose, beside one.
const SPEEDS: [f32; 6] = [0.5, 0.75, 1.25, 1.5, 1.75, 2.0];

/// `seconds` of a pure tone at `hertz`, at half scale.
fn tone(hertz: f32, seconds: f32) -> Vec<f32> {
    let length = (seconds * RATE as f32) as usize;
    (0..length)
        .map(|at| 0.5 * (TAU * hertz * at as f32 / RATE as f32).sin())
        .collect()
}

/// The pitch of `samples`, from how often they cross zero upward. The
/// first and last tenth are left out, where a stretch fades in and out.
fn pitch(samples: &[f32]) -> f32 {
    let edge = samples.len() / 10;
    let middle = &samples[edge..samples.len() - edge];
    let rising = middle
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count();
    rising as f32 * RATE as f32 / middle.len() as f32
}

#[test]
fn a_stretch_lasts_the_clip_divided_by_the_speed() {
    let clip = tone(220.0, 1.0);
    for speed in SPEEDS {
        let expected = (clip.len() as f32 / speed).round() as usize;
        assert_eq!(
            stretch(clip.clone(), RATE, speed).len(),
            expected,
            "{speed}"
        );
    }
}

#[test]
fn at_one_or_at_no_real_speed_the_clip_is_as_it_was() {
    let clip = tone(220.0, 0.2);
    for speed in [1.0, 0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(stretch(clip.clone(), RATE, speed), clip, "{speed}");
    }
}

/// The point of it: a voice slowed or hurried sounds at its own pitch,
/// where reading the clip faster would raise it by the speed.
#[test]
fn a_tone_keeps_its_pitch_at_every_speed() {
    let hertz = 220.0;
    let clip = tone(hertz, 1.0);
    for speed in SPEEDS {
        let heard = pitch(&stretch(clip.clone(), RATE, speed));
        let off = (heard - hertz).abs() / hertz;
        assert!(off < 0.02, "{speed}: {heard} Hz");
    }
}

/// Every sample is a weighed mean of the input's, so none can leave the
/// range the input keeps to, however the frames fall.
#[test]
fn no_sample_leaves_the_range_of_the_clip() {
    let clip: Vec<f32> = tone(180.0, 0.5)
        .iter()
        .zip(tone(1_300.0, 0.5))
        .map(|(low, high)| (low + high).clamp(-1.0, 1.0))
        .collect();
    for speed in SPEEDS {
        let stretched = stretch(clip.clone(), RATE, speed);
        assert!(
            stretched.iter().all(|sample| sample.abs() <= 1.0),
            "{speed}"
        );
    }
}

#[test]
fn silence_stays_silent() {
    let clip = vec![0.0; RATE as usize / 2];
    for speed in SPEEDS {
        assert!(
            stretch(clip.clone(), RATE, speed)
                .iter()
                .all(|sample| *sample == 0.0)
        );
    }
}

/// A clip shorter than one frame still comes back the length asked for at
/// its own pitch, and an empty one comes back empty.
#[test]
fn a_clip_shorter_than_a_frame_still_lasts_what_it_should() {
    let clip = tone(220.0, 0.01);
    assert_eq!(stretch(clip.clone(), RATE, 0.5).len(), clip.len() * 2);
    assert_eq!(stretch(clip.clone(), RATE, 2.0).len(), clip.len() / 2);
    assert_eq!(stretch(Vec::new(), RATE, 2.0), [] as [f32; 0]);
}

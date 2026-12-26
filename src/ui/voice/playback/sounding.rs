//! What a clip sounds as, and what its end means, whatever it is played on.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::{Clip, Command, Shared, Silence};
use crate::common::clip::stretch;

/// Whether the sink emptying is a clip played to its end, which is what
/// carries a reading on.
#[derive(Debug, Default)]
pub(super) struct Ending {
    /// A clip is in the sink, so emptying is its end rather than the
    /// silence before the first one.
    pub(super) is_sounding: bool,
    /// That clip is a sample, whose end carries nothing on.
    is_preview: bool,
}

impl Ending {
    /// Notes what kind of clip `command` hands over, before it is carried
    /// out.
    pub(super) fn heard(&mut self, command: &Command) {
        match command {
            Command::Play(..) => self.is_preview = false,
            Command::Preview(..) => self.is_preview = true,
            _ => (),
        }
    }

    /// Leaves in `shared` how far into its clip the sink has got, and, once it
    /// is empty, the end of the clip played.
    pub(super) fn tell(&mut self, shared: &Shared, reached: Duration, is_empty: bool) {
        (shared.position).store(reached.as_millis() as u64, Ordering::Relaxed);
        if is_empty && self.emptied() {
            shared.completed.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Answers, once the sink is empty, whether a played clip just ended,
    /// and forgets the clip so its end is counted once.
    fn emptied(&mut self) -> bool {
        let ended = self.is_sounding && !self.is_preview;
        self.is_sounding = false;
        ended
    }
}

/// The samples of `clip` as they sound: at `speed`, with `silence` around them.
pub(super) fn sounded(clip: Clip, speed: f32, silence: Silence) -> Vec<f32> {
    let mut samples = stretch(clip.samples, clip.sample_rate, speed);
    add_silence(&mut samples, clip.sample_rate, silence);
    samples
}

/// Puts `silence` around `samples`, at `rate` a second.
fn add_silence(samples: &mut Vec<f32>, rate: u32, silence: Silence) {
    let silent = |rest: Duration| (rest.as_secs_f64() * f64::from(rate)).round() as usize;
    samples.splice(..0, std::iter::repeat_n(0.0, silent(silence.before)));
    samples.resize(samples.len() + silent(silence.after), 0.0);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Clip, Command, Ending, Silence, add_silence};

    fn clip() -> Clip {
        Clip {
            samples: vec![0.0; 4],
            sample_rate: 24_000,
            marks: Vec::new(),
        }
    }

    /// `command` handed to the thread, with whether `apply` left a clip
    /// in the sink after it.
    fn hand(ending: &mut Ending, command: &Command, sounding_after: bool) {
        ending.heard(command);
        ending.is_sounding = sounding_after;
    }

    #[test]
    fn a_silence_is_that_long_on_each_side_of_the_clip() {
        let mut samples = vec![1.0; 2];
        let silence = Silence {
            before: Duration::from_millis(1),
            after: Duration::from_millis(3),
        };
        add_silence(&mut samples, 1_000, silence);

        assert_eq!(samples, [0.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_played_clip_ends_once() {
        let mut ending = Ending::default();
        hand(
            &mut ending,
            &Command::Play(clip(), 1.0, Silence::default()),
            true,
        );

        assert!(ending.emptied());
        assert!(!ending.emptied());
    }

    #[test]
    fn a_sample_never_ends_a_clip() {
        let mut ending = Ending::default();
        hand(&mut ending, &Command::Preview(clip(), 1.0), true);

        assert!(!ending.emptied());
    }

    #[test]
    fn a_clip_played_after_a_sample_ends() {
        let mut ending = Ending::default();
        hand(&mut ending, &Command::Preview(clip(), 1.0), true);
        hand(
            &mut ending,
            &Command::Play(clip(), 1.0, Silence::default()),
            true,
        );

        assert!(ending.emptied());
    }

    #[test]
    fn a_stopped_clip_ends_nothing() {
        let mut ending = Ending::default();
        hand(
            &mut ending,
            &Command::Play(clip(), 1.0, Silence::default()),
            true,
        );
        hand(&mut ending, &Command::Stop, false);

        assert!(!ending.emptied());
    }
}

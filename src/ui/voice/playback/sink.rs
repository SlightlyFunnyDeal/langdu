//! The thread that owns the audio device, and what it does with a command.
//!
//! Opening the device is left until the first clip, so a machine with no
//! audio still reads.
//!
//! A clip is stretched to the speed it is played at here rather than where
//! it is handed over: tens of milliseconds a sentence is too long for a
//! frame and nothing beside the start of a clip already waiting on this
//! thread.

use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink};

use super::{Clip, Command, Shared, Silence};
use crate::common::clip::stretch;

/// The synthesized audio is one channel.
const MONO: NonZeroU16 = NonZeroU16::new(1).expect("one is not zero");

/// How often the thread looks at the sink while waiting for a command.
const TICK: Duration = Duration::from_millis(16);

struct Device {
    _sink: MixerDeviceSink,
    player: rodio::Player,
}

fn open() -> Option<Device> {
    let mut sink = DeviceSinkBuilder::open_default_sink().ok()?;
    sink.log_on_drop(false);
    let player = rodio::Player::connect_new(sink.mixer());
    Some(Device {
        _sink: sink,
        player,
    })
}

pub(super) fn run(inbox: &Receiver<Command>, shared: &Arc<Shared>) {
    // The outer `None` is "not tried yet" and the inner one "no device",
    // which is what keeps a silent machine from probing on every clip.
    let mut device: Option<Option<Device>> = None;
    let mut ending = Ending::default();
    loop {
        match inbox.recv_timeout(TICK) {
            Ok(command) => {
                let Some(open) = device.get_or_insert_with(open) else {
                    continue;
                };
                ending.heard(&command);
                ending.is_sounding = apply(command, open, ending.is_sounding);
            }
            Err(RecvTimeoutError::Timeout) => (),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(Some(open)) = device.as_ref() else {
            continue;
        };
        shared
            .position
            .store(open.player.get_pos().as_millis() as u64, Ordering::Relaxed);
        if open.player.empty() && ending.emptied() {
            shared.completed.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Whether the sink emptying is a clip played to its end, which is what
/// carries a reading on.
#[derive(Debug, Default)]
struct Ending {
    /// A clip is in the sink, so emptying is its end rather than the
    /// silence before the first one.
    is_sounding: bool,
    /// That clip is a sample, whose end carries nothing on.
    is_preview: bool,
}

impl Ending {
    /// Notes what kind of clip `command` hands over, before it is carried
    /// out.
    fn heard(&mut self, command: &Command) {
        match command {
            Command::Play(..) => self.is_preview = false,
            Command::Preview(..) => self.is_preview = true,
            _ => (),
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

/// Carries out one command, answering whether a clip is in the sink after
/// it.
fn apply(command: Command, device: &Device, sounding: bool) -> bool {
    match command {
        Command::Play(clip, speed, silence) => sound(device, clip, speed, silence) || sounding,
        Command::Preview(clip, speed) => sound(device, clip, speed, Silence::default()) || sounding,
        Command::Pause => {
            device.player.pause();
            sounding
        }
        Command::Resume => {
            device.player.play();
            sounding
        }
        Command::Seek(position) => {
            let _ = device.player.try_seek(position);
            sounding
        }
        Command::Stop => {
            device.player.clear();
            false
        }
    }
}

/// Puts `clip` in the sink in place of whatever is there, `silence` around
/// it, answering whether it could.
fn sound(device: &Device, clip: Clip, speed: f32, silence: Silence) -> bool {
    let Some(rate) = NonZeroU32::new(clip.sample_rate) else {
        return false;
    };
    device.player.clear();
    let mut samples = stretch(clip.samples, clip.sample_rate, speed);
    add_silence(&mut samples, clip.sample_rate, silence);
    device
        .player
        .append(SamplesBuffer::new(MONO, rate, samples));
    device.player.play();
    // The sink goes on answering the end of a clip played out until the
    // next one's first tick.
    let _ = device.player.try_seek(Duration::ZERO);
    true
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

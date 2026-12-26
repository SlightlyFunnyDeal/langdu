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
use std::thread;
use std::time::Duration;

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink};

use super::sounding::{Ending, sounded};
use super::{Clip, Command, Shared, Silence};
use crate::client::device::outlived_here;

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

/// Starts the thread, which does what it hears on `inbox` and leaves what
/// comes of it in `shared`.
///
/// # Panics
///
/// The operating system refuses a thread.
pub(super) fn start(inbox: Receiver<Command>, shared: Arc<Shared>) {
    thread::Builder::new()
        .name("playback".into())
        .spawn(move || {
            outlived_here();
            run(&inbox, &shared);
        })
        .expect("spawning the playback thread");
}

fn run(inbox: &Receiver<Command>, shared: &Shared) {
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
    let samples = sounded(clip, speed, silence);
    device
        .player
        .append(SamplesBuffer::new(MONO, rate, samples));
    device.player.play();
    // The sink goes on answering the end of a clip played out until the
    // next one's first tick.
    let _ = device.player.try_seek(Duration::ZERO);
    true
}

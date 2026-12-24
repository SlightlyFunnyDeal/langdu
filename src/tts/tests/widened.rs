//! The voice as a graphics device without half precision loads it, its text
//! vocabulary widened, speaking on this card, which has half precision but is
//! told to load as one without. What it widens is `tts::load::tests`'s to
//! hold; this holds that the result runs on wgpu.
//!
//! Run as a group of its own, never beside another test: a second voice in
//! the process starves on what the first still holds on the device.

use burn::prelude::{Device, DeviceKind};

use super::support::{load_voice_on, speaking};
use crate::tts::Narrowing;

/// A sentence of prose, short enough to be quick.
const SENTENCE: &str = "外面的雨還沒有停，屋簷下積了一灘水。";

/// Frames to allow it, which it does not reach.
const FRAMES: usize = 256;

#[test]
#[ignore = "needs the downloaded model and a graphics device"]
fn a_widened_voice_speaks_on_a_graphics_device() {
    let device = Device::wgpu(DeviceKind::DefaultDevice);
    let voice = load_voice_on(&device, Narrowing::Widened);

    let audio = voice
        .say(SENTENCE, &speaking(FRAMES))
        .expect("the sentence speaks");
    let reserved = device
        .memory_pool_usage()
        .expect("a device that reports its memory")
        .bytes_reserved;
    println!(
        "{} samples; the pool reserved {}MB",
        audio.dims()[0],
        reserved >> 20
    );
    assert!(audio.dims()[0] > 0, "nothing was said");
}

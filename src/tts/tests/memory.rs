//! What a pass reserves on a graphics device, over a sentence long enough
//! for the growth to show.
//!
//! What is held is that the pool stops growing, which is what writing the
//! cache in place is for. What is not held is the device's own peak: cubecl
//! reports its own pool, which on this card is 3579MB from frame 4 on, and
//! what the driver holds beyond it is outside that accounting and measured
//! nowhere here.
//!
//! Run as a group of its own, never beside another test, since it holds a
//! whole voice on a device and wants that device to itself: a second model in the process starves on
//! what the first is still holding, cubecl's pool never handing a page back.

use super::support::{load_voice_on, speaking};
use burn::prelude::{Device, DeviceKind};

use crate::tts::Narrowing;

/// The sentence the terminal lost a device over, which speaks in 457 frames
/// and, under a cache that grows by concatenation, takes one more 128MB
/// page on the way.
const SENTENCE: &str = "台指期夜盤25日開盤時，受美股電子盤反彈帶動，以45,093點、上漲61點開出後，\
    雖一度受買盤追價無力影響而翻黑小跌12點，但在國際油價持續走跌、美債殖利率壓回中，\
    快速上衝至45,338點、上漲306點，而截至晚間約21點，指數來到約45,247點、上漲215點。";

/// Past what a sentence of this length is allowed, so that its own cap of 856
/// is what bounds the pass, as it was when the terminal lost the device.
const FRAMES: usize = 2048;

/// Frames by which the pool has handed out everything a step asks for. The
/// caches are allocated at the prefill, but the code predictor's are not
/// reached until the first frame, and a pool serves a size it has not seen
/// before by growing.
const SETTLED: usize = 4;

/// What the pass may reserve past that, measured rather than chosen: the
/// trajectory over this sentence is flat to the byte from frame 4 onward,
/// where growing by concatenation took one more 128MB page. A megabyte is
/// the smallest bound that tells those apart without pinning the test to a
/// driver's page arithmetic.
const SLACK: u64 = 1024 * 1024;

/// The claim the in-place cache rests on, held against a card rather than
/// against arithmetic: what a pass reserves stops growing once the pool has
/// served every shape a step asks for.
///
/// Every sample is taken inside the generation loop, one per frame, so what
/// is measured is the loop rather than the waveform decoded after it. A
/// cache that asks for a buffer one position longer than the last, per
/// layer, per frame, takes 5375MB to 5503MB over this sentence, which is
/// what the bound is set to tell apart.
///
/// The device may still complain while this runs. It is a sentence that
/// asks a great deal of an 8GB card, and what is claimed here is the shape
/// of the pool rather than that the card can hold the pass.
#[test]
#[ignore = "needs the downloaded model and a graphics device"]
fn what_a_long_sentence_reserves_stops_growing() {
    let device = Device::wgpu(DeviceKind::DefaultDevice);
    let voice = load_voice_on(&device, Narrowing::Kept);

    let mut reserved = Vec::new();
    voice
        .say_each(
            &[SENTENCE],
            &speaking(FRAMES),
            |_, _| {},
            || {
                let usage = device
                    .memory_pool_usage()
                    .expect("a device that reports its memory");
                reserved.push(usage.bytes_reserved);
                true
            },
        )
        .expect("the sentence speaks");

    assert!(
        reserved.len() > SETTLED,
        "{} frames is too few to say anything about growth",
        reserved.len()
    );
    let settled = reserved[SETTLED];
    let peak = reserved[SETTLED..].iter().copied().max().expect("a frame");

    println!(
        "{} frames; reserved {}MB at the first, {}MB at frame {SETTLED}, \
         {}MB at its peak thereafter",
        reserved.len(),
        reserved[0] >> 20,
        settled >> 20,
        peak >> 20
    );
    assert!(
        peak <= settled + SLACK,
        "the pass grew by {} bytes after frame {SETTLED}",
        peak - settled
    );
}

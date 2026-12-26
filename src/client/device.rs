//! Watching for the graphics device running out of memory, and deciding
//! what a panic leaves the reader looking at.
//!
//! A driver that can give no more does not return an error: wgpu hands it
//! to the device's handler for uncaptured errors, on the thread that owns
//! the device queue rather than on the one that asked for the memory, and
//! computing carries on through an allocation that never happened. What
//! comes back from that is not a failure but a clip of silence, which the
//! cache would keep as that sentence's reading. So the handler is ours,
//! and it remembers the failure for the pass in flight to be judged by.
//!
//! A panic hook is the only place that can tell a panic the app outlives
//! from one that ends it, which is what decides whether the terminal is put
//! back: the framework's own hook restores it for either, and a reader
//! whose voice failed is still reading.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use rust_i18n::t;

#[cfg(test)]
pub(in crate::client) use self::graphics::device_errored;
pub use self::graphics::graphics;
#[cfg(not(target_arch = "wasm32"))]
pub use self::graphics::{keep_graphics_cache, voice_device};
use crate::client::voice::VoiceKind;

#[cfg_attr(target_arch = "wasm32", path = "device/page.rs")]
mod graphics;

/// What the reader is told of a clip made through a failed allocation.
#[must_use]
pub fn device_full() -> String {
    t!("device.full").into_owned()
}

/// What it says once the voice has stopped for a pass of several rows.
///
/// Measured rather than assumed: a device that has failed once fails again
/// on the next batch, however small. cubecl's pools do not hand memory back
/// to the driver, so what the failed batch took is still taken — which is
/// why this names the flag that would make the next run fit rather than
/// offering to carry on.
#[must_use]
pub fn device_lost() -> String {
    t!("device.lost").into_owned()
}

/// What the voice says when it gives a device up, which depends on what it
/// was asked for.
///
/// A batch costs its width times its longest row, and the flag bounds the
/// width alone: one long sentence exhausts a card at a batch of one, where
/// asking for a smaller batch is asking for what the reader already had.
/// What is too big is then the sentence, so that is what is named - and it
/// leads, being what a reader reads first of a message that wraps.
///
/// Beside a voice that reads one sentence at a time the device holds only
/// the translator, whose width the flag may not set there, so `--cpu` is
/// named instead: it moves the translator alone off the card.
#[must_use]
pub fn lost_message(rows: usize, longest: usize, voice: VoiceKind) -> String {
    match (rows, longest) {
        (1, 1) => t!("device.sentence-too-long.one", length = longest).into_owned(),
        (1, _) => t!("device.sentence-too-long.other", length = longest).into_owned(),
        _ if voice.reads_one_at_a_time() => t!("device.lost-translating").into_owned(),
        _ => device_lost(),
    }
}

/// Why the device failed, if it has.
static DEVICE_TROUBLE: Mutex<Option<String>> = Mutex::new(None);

/// Whether the reader has taken the terminal over.
static TERMINAL_HELD: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Whether a panic here is one the reader goes on reading through.
    ///
    /// Said by the threads this app spawns rather than worked out from a
    /// thread's name, so that anything it did not spawn - a framework's
    /// pool, an audio library's - fails closed and is reported, which is
    /// what a panic nobody planned for should do.
    static OUTLIVED: Cell<bool> = const { Cell::new(false) };
}

/// Watches for a panic the reader reads through, once per process: the
/// device's own failures reach `device_errored` instead.
///
/// Installed after the framework's own hook so that it wraps rather than is
/// wrapped: the framework restores the terminal for every panic it sees,
/// and one on a thread the app outlives must leave the page where it is.
/// What is kept back from the screen is written to the log instead, since
/// a message swallowed and recorded nowhere is what left a device failure
/// with nothing to read.
pub fn watch_panics() {
    static INSTALLED: Once = Once::new();

    INSTALLED.call_once(|| {
        let inward = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panicked| {
            let message = panicked.to_string();
            let is_outlived = is_outlived_here();
            if is_outlived {
                tracing::error!(%message, "a thread panicked");
            } else {
                tracing::error!(%message, "the reader panicked");
            }
            if !is_outlived || !TERMINAL_HELD.load(Ordering::Relaxed) {
                inward(panicked);
            }
        }));
    });
}

/// Says that a panic on this thread is one the reader reads through, before
/// a thread this app starts does its work.
pub fn outlived_here() {
    OUTLIVED.with(|outlived| outlived.set(true));
}

/// Whether this thread has said so.
pub(in crate::client) fn is_outlived_here() -> bool {
    OUTLIVED.with(Cell::get)
}

/// Says that the reader now holds the terminal, so a panic it reads
/// through is kept off the screen rather than drawn over the page.
pub fn took_the_terminal() {
    TERMINAL_HELD.store(true, Ordering::Relaxed);
}

/// Says that it no longer does, so what panics while the threads are being
/// put down is printed rather than kept from a screen nobody is drawing.
pub fn gave_up_the_terminal() {
    TERMINAL_HELD.store(false, Ordering::Relaxed);
}

/// Keeps why the device failed, for the pass in flight to be judged by.
fn remember(why: &str) {
    if let Ok(mut trouble) = DEVICE_TROUBLE.lock() {
        *trouble = Some(why.to_owned());
    }
}

/// Why the device has failed, if it has, leaving it said.
pub fn device_trouble() -> Option<String> {
    DEVICE_TROUBLE.lock().ok()?.clone()
}

/// Forgets a failure, so that what is asked next is judged on its own.
pub fn forget_device_trouble() {
    if let Ok(mut trouble) = DEVICE_TROUBLE.lock() {
        *trouble = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{device_full, device_lost, lost_message};
    use crate::client::voice::VoiceKind;
    use burn::tensor::wgpu::wgpu;

    #[test]
    fn what_a_lost_device_advises_depends_on_what_was_asked_of_it() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        for voice in [VoiceKind::Qwen3, VoiceKind::Kokoro] {
            let one = lost_message(1, 132, voice);
            assert!(one.contains("132"), "{one}");
            assert!(!one.contains("--batch"), "{one}");
        }

        assert_eq!(lost_message(8, 20, VoiceKind::Qwen3), device_lost());
        let translating = lost_message(8, 20, VoiceKind::Kokoro);
        assert!(translating.contains("--cpu"), "{translating}");
        assert!(!translating.contains("--batch"), "{translating}");
    }

    use super::{device_errored, device_trouble, forget_device_trouble};
    use crate::test_process::in_own_process;

    /// The driver's out-of-memory is kept for the pass in flight; any other
    /// error of the device's is only logged, so nothing is held against
    /// the pass for it.
    #[test]
    fn only_the_drivers_out_of_memory_is_held_against_a_pass() {
        in_own_process(
            "client::device::tests::only_the_drivers_out_of_memory_is_held_against_a_pass",
            || {
                forget_device_trouble();
                device_errored(wgpu::Error::Validation {
                    source: "a kernel bound the wrong buffer".into(),
                    description: "a kernel bound the wrong buffer".to_owned(),
                });
                assert!(device_trouble().is_none(), "a validation error was kept");

                device_errored(wgpu::Error::OutOfMemory {
                    source: "the card is full".into(),
                });
                assert_eq!(device_trouble(), Some(device_full()));
                assert_eq!(device_trouble(), Some(device_full()), "it was taken");

                forget_device_trouble();
                assert!(device_trouble().is_none(), "it was not forgotten");
            },
        );
    }
}

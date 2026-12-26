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
use std::sync::{Arc, Mutex, Once, OnceLock};

use burn::cubecl::config::cache::CacheConfig;
use burn::cubecl::config::{CubeClRuntimeConfig, RuntimeConfig};
use burn::prelude::Device;
use burn::tensor::wgpu::wgpu::{self, AdapterInfo, DeviceType};
use rust_i18n::t;

use crate::client::paths::cache_dir;
use crate::client::voice::VoiceKind;

/// Points cubecl's cache of tuned and compiled kernels at our cache
/// directory. Nothing is written there while burn's `persistence` feature is
/// off, as it is here; with it on, cubecl left to itself would write under
/// the outermost `Cargo.toml` above where the reader was started, which is a
/// checkout's `target/` or wherever a reader happens to be. Its environment
/// variables are still read; a `cubecl.toml` is not. Once, before any device
/// is made.
pub fn keep_graphics_cache() {
    CubeClRuntimeConfig::try_set(graphics_config());
}

/// cubecl's defaults, kept in our cache directory, under its variables.
fn graphics_config() -> CubeClRuntimeConfig {
    let mut config = CubeClRuntimeConfig::default();
    config.environment.path = CacheConfig::Directory(cache_dir().join("cubecl"));
    config.override_from_env()
}

/// AMD's PCI vendor id, which is what wgpu reports as an adapter's vendor.
const AMD: u32 = 0x1002;

/// The graphics device, opened once a process, and what its adapter says of
/// itself.
///
/// Opened through burn's options because naming the default device opens it
/// lazily and keeps the adapter to itself, and a runtime opened one way
/// cannot be opened the other afterwards: every caller in the client comes
/// here. The device's uncaptured errors are [`device_errored`]'s from then
/// on, in place of the handler cubecl installed as it opened.
///
/// # Errors
///
/// No adapter would open, or something opened the runtime another way first.
pub fn graphics() -> Result<&'static (Device, AdapterInfo), String> {
    static OPENED: OnceLock<Result<(Device, AdapterInfo), String>> = OnceLock::new();
    OPENED
        .get_or_init(|| {
            let (device, setup) = Device::wgpu_options()
                .init_with_setup()
                .map_err(|error| error.to_string())?;
            setup.device.on_uncaptured_error(Arc::new(device_errored));
            let adapter = setup.adapter.get_info();
            tracing::info!(name = %adapter.name, driver = %adapter.driver, "the graphics device opened");
            Ok((device, adapter))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Whether the models must not compute on this adapter: an integrated AMD
/// chip, on which Qwen3's synthesis hung the chip that draws the desktop in
/// every run tried, whatever the size of a submission. Apple's integrated
/// chips and every discrete card are left alone.
fn is_barred(adapter: &AdapterInfo) -> bool {
    adapter.vendor == AMD && adapter.device_type == DeviceType::IntegratedGpu
}

/// Where the synthesis thread computes, and whether it was moved to the CPU
/// off a barred adapter: the CPU when asked or moved, the graphics device
/// otherwise.
///
/// # Errors
///
/// The graphics device would not open.
pub fn voice_device(on_cpu: bool) -> Result<(Device, bool), String> {
    if on_cpu {
        return Ok((Device::flex(), false));
    }
    let (device, adapter) = graphics()?;
    if is_barred(adapter) {
        tracing::warn!(name = %adapter.name, "the voice is kept off an integrated AMD chip");
        return Ok((Device::flex(), true));
    }
    Ok((device.clone(), false))
}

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
/// device's own failures reach [`device_errored`] instead.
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
            let is_outlived = OUTLIVED.with(Cell::get);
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

/// Says that a panic on this thread is one the reader reads through, which
/// is what the threads this app spawns declare of themselves.
pub fn outlived_here() {
    OUTLIVED.with(|outlived| outlived.set(true));
}

/// Whether this thread has said so.
#[cfg(test)]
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

/// What becomes of an error of the device's that no scope caught.
///
/// cubecl's own handler panics with it, on the thread that owns the device
/// queue, where cubecl catches the panic and carries on; this keeps an
/// out-of-memory for the pass or the read in flight to be judged by, and
/// logs anything else, the reader going on. cubecl stays quiet once the
/// device is lost, by a flag it keeps to itself, so this logs those too.
pub(in crate::client) fn device_errored(error: wgpu::Error) {
    match error {
        wgpu::Error::OutOfMemory { source } => {
            tracing::warn!(%source, "the graphics device ran out of memory");
            remember(&device_full());
        }
        other => tracing::error!(%other, "the graphics device reported an error"),
    }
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
    use super::{AMD, device_full, device_lost, graphics_config, is_barred, lost_message};
    use crate::client::voice::VoiceKind;
    use burn::tensor::wgpu::wgpu::{self, AdapterInfo, Backend, DeviceType};

    /// What an adapter says of itself, as far as the rule reads it.
    fn adapter(vendor: u32, device_type: DeviceType) -> AdapterInfo {
        AdapterInfo {
            vendor,
            ..AdapterInfo::new(device_type, Backend::Vulkan)
        }
    }

    /// The Phoenix chip that hung is kept off; the cards beside it, Apple's
    /// chips and Intel's are not.
    #[test]
    fn only_an_integrated_amd_chip_is_barred() {
        assert!(is_barred(&adapter(AMD, DeviceType::IntegratedGpu)));
        for spared in [
            adapter(0x10de, DeviceType::DiscreteGpu),
            adapter(AMD, DeviceType::DiscreteGpu),
            adapter(0x106b, DeviceType::IntegratedGpu),
            adapter(0x8086, DeviceType::IntegratedGpu),
        ] {
            assert!(!is_barred(&spared), "{spared:?}");
        }
    }

    /// The adapter this machine opens, and whether the voice is kept off
    /// it, loading no model: run by hand, with
    /// `VK_LOADER_DRIVERS_DISABLE='*nvidia*'` to be shown the integrated
    /// chip.
    #[test]
    #[ignore = "needs a graphics device"]
    fn the_graphics_device_says_what_it_is() {
        let (_, opened) = super::graphics().expect("the graphics device opens");
        println!("{opened:?}: barred {}", is_barred(opened));
    }

    /// cubecl is told to keep what it tunes in our cache directory, not
    /// under whatever checkout the reader was started in.
    #[test]
    fn the_graphics_cache_is_kept_in_ours() {
        let kept = graphics_config().environment.path.root();
        assert_eq!(kept, crate::client::paths::cache_dir().join("cubecl"));
    }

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

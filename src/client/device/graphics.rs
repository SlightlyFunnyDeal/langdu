//! The graphics device: opened once, kept off a chip the models hang, and its
//! errors taken from cubecl.

use std::sync::{Arc, OnceLock};

use burn::cubecl::config::cache::CacheConfig;
use burn::cubecl::config::{CubeClRuntimeConfig, RuntimeConfig};
use burn::prelude::Device;
use burn::tensor::wgpu::wgpu::{self, AdapterInfo, DeviceType};

use super::{device_full, remember};
use crate::client::paths::cache_dir;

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

#[cfg(test)]
mod tests {
    use super::{AMD, graphics_config, is_barred};
    use burn::tensor::wgpu::wgpu::{AdapterInfo, Backend, DeviceType};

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
}

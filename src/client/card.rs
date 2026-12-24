//! A sleeping graphics card left asleep.
//!
//! On a laptop with two graphics cards the NVIDIA one suspends itself while
//! nothing uses it, and listing the cards through its Vulkan driver wakes
//! it: some 2.3 s before the window's first frame, measured, for a card the
//! window does not need. So the window starts itself again with that driver
//! kept out, where nothing in the session needs the card. That session
//! computes where `client::device` puts it: on the CPU beside an AMD chip,
//! which Qwen3 hangs.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::client::fetch::Fetchable;
use crate::client::settings::Settings;
use crate::client::voice::VoiceKind;

/// Set on the start made again, which leaves the NVIDIA card asleep.
const LEFT_ASLEEP: &str = "LANGDU_CARD_ASLEEP";

/// The Vulkan loader's drivers kept out, which a start made again sets.
const DISABLED: &str = "VK_LOADER_DRIVERS_DISABLE";

/// The Vulkan loader's choice of drivers: any of them set is the reader's
/// own choice, left as it is.
const CHOSEN: [&str; 3] = [DISABLED, "VK_DRIVER_FILES", "VK_ICD_FILENAMES"];

/// Where Linux lists the PCI devices, a directory of files each.
const DEVICES: &str = "/sys/bus/pci/devices";

const NVIDIA: &str = "0x10de";

/// The makers whose chip can draw the window instead, and what their Vulkan
/// drivers' files are named with.
const DRAWERS: [(&str, &[&str]); 2] = [("0x1002", &["radeon", "amd"]), ("0x8086", &["intel"])];

/// Starts this process again with NVIDIA's Vulkan driver kept out, where
/// `settings` need no graphics card, an NVIDIA card sleeps, and a card of
/// another maker has a driver to draw the window with; returns where it
/// does not, or could not.
pub fn leave_asleep(settings: &Settings) {
    let is_chosen = CHOSEN.iter().any(|name| env::var_os(name).is_some());
    if is_chosen || needs_card(settings) {
        return;
    }
    let devices = Path::new(DEVICES);
    if is_asleep(devices) && can_draw(devices, &driver_dirs()) {
        restart();
    }
}

/// Whether this is the start made again, which leaves the NVIDIA card
/// asleep.
#[must_use]
pub fn left_asleep() -> bool {
    env::var_os(LEFT_ASLEEP).is_some()
}

/// Qwen3 on the card, or a translator other than the one fetched, which
/// the CPU runs at a quarter of the card's pace where it is the larger one.
fn needs_card(settings: &Settings) -> bool {
    !settings.cpu
        && (settings.voice == VoiceKind::Qwen3
            || Fetchable::translator_in(&settings.translator) != Some(Fetchable::Translator))
}

/// Whether an NVIDIA display card under `devices` is suspended, which one
/// driving a lit display is not.
fn is_asleep(devices: &Path) -> bool {
    cards(devices)
        .any(|(maker, card)| maker == NVIDIA && read(&card, "power/runtime_status") == "suspended")
}

/// Whether a display card under `devices` is one whose driver has a file
/// in one of `dirs`.
fn can_draw(devices: &Path, dirs: &[PathBuf]) -> bool {
    let drivers: Vec<String> = dirs
        .iter()
        .flat_map(|dir| fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|file| file.file_name().to_string_lossy().into_owned())
        .collect();
    let has_driver = |words: &[&str]| {
        drivers
            .iter()
            .any(|file| words.iter().any(|word| file.contains(word)))
    };
    cards(devices).any(|(maker, _)| {
        DRAWERS
            .iter()
            .any(|(drawer, words)| *drawer == maker && has_driver(words))
    })
}

/// Each display card under `devices`, by its maker's PCI id.
fn cards(devices: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    fs::read_dir(devices)
        .into_iter()
        .flatten()
        .flatten()
        .map(|device| device.path())
        .filter(|device| read(device, "class").starts_with("0x03"))
        .map(|card| (read(&card, "vendor"), card))
}

/// What `device`'s `file` says, or nothing.
fn read(device: &Path, file: &str) -> String {
    fs::read_to_string(device.join(file))
        .map(|said| said.trim().to_owned())
        .unwrap_or_default()
}

/// Where the Vulkan loader finds drivers' files, as distributions install
/// them.
fn driver_dirs() -> Vec<PathBuf> {
    let shared = env::var_os("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    env::split_paths(&shared)
        .chain([PathBuf::from("/etc")])
        .map(|dir| dir.join("vulkan/icd.d"))
        .collect()
}

/// Becomes the same command with NVIDIA's driver kept out, as
/// `langdu-desktop` becomes `langdu`; logs why where it cannot.
#[cfg(unix)]
fn restart() {
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    let error = match env::current_exe() {
        Ok(me) => Command::new(me)
            .args(env::args_os().skip(1))
            .env(DISABLED, "*nvidia*")
            .env(LEFT_ASLEEP, "1")
            .exec(),
        Err(error) => error,
    };
    tracing::warn!(%error, "could not start again with the graphics card left asleep");
}

/// No sleeping card is found where there is no `/sys` to find it in.
#[cfg(not(unix))]
const fn restart() {}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{can_draw, is_asleep, needs_card};
    use crate::client::fixtures::temp_dir;
    use crate::client::settings::Settings;
    use crate::client::voice::VoiceKind;

    fn device(devices: &Path, name: &str, class: &str, maker: &str, status: &str) {
        let at = devices.join(name);
        fs::create_dir_all(at.join("power")).expect("the device");
        fs::write(at.join("class"), format!("{class}\n")).expect("its class");
        fs::write(at.join("vendor"), format!("{maker}\n")).expect("its maker");
        fs::write(at.join("power/runtime_status"), format!("{status}\n")).expect("its state");
    }

    /// The laptop measured: an NVIDIA card, its sound beside it, and the
    /// AMD chip driving the displays.
    fn laptop(name: &str, nvidia: &str, sound: &str) -> std::path::PathBuf {
        let devices = temp_dir(name);
        device(&devices, "0000:01:00.0", "0x030000", "0x10de", nvidia);
        device(&devices, "0000:01:00.1", "0x040300", "0x10de", sound);
        device(&devices, "0000:c3:00.0", "0x030000", "0x1002", "active");
        devices
    }

    #[test]
    fn a_suspended_nvidia_card_is_asleep_and_an_active_one_is_not() {
        let asleep = laptop("card-asleep", "suspended", "suspended");
        assert!(is_asleep(&asleep));
        // Its sound suspends apart from it, and is no card.
        let awake = laptop("card-awake", "active", "suspended");
        assert!(!is_asleep(&awake));
        let _ = fs::remove_dir_all(asleep);
        let _ = fs::remove_dir_all(awake);
    }

    #[test]
    fn the_amd_chip_draws_only_with_its_own_driver() {
        let devices = laptop("card-drivers", "suspended", "suspended");
        let drivers = temp_dir("card-icd");
        fs::create_dir_all(&drivers).expect("the drivers' directory");
        fs::write(drivers.join("nvidia_icd.json"), "{}").expect("NVIDIA's");
        assert!(!can_draw(&devices, std::slice::from_ref(&drivers)));

        fs::write(drivers.join("radeon_icd.x86_64.json"), "{}").expect("RADV's");
        assert!(can_draw(&devices, std::slice::from_ref(&drivers)));
        let _ = fs::remove_dir_all(devices);
        let _ = fs::remove_dir_all(drivers);
    }

    #[test]
    fn qwen3_and_another_translator_need_the_card_unless_on_the_cpu() {
        let kokoro = Settings::default();
        assert!(!needs_card(&kokoro));
        let qwen3 = Settings {
            voice: VoiceKind::Qwen3,
            ..Settings::default()
        };
        assert!(needs_card(&qwen3));
        let larger = Settings {
            translator: "models/qwen3-1.7b".into(),
            ..Settings::default()
        };
        assert!(needs_card(&larger));
        assert!(!needs_card(&Settings { cpu: true, ..qwen3 }));
    }
}

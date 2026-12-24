//! Where things are: the directories a session writes under, each
//! platform's own, and where the fetch leaves what it downloads.

use std::path::{Path, PathBuf};

use etcetera::BaseStrategy;

/// Where `langdu fetch translator` leaves the checkpoint that translates, in
/// the data directory, as `models` does beside the Qwen3 voice. The smaller
/// of the two translators: what fits beside that voice on a card that holds
/// one of them at a time.
pub const DEFAULT_TRANSLATOR: &str = "models/qwen3-0.6b";

/// Where `langdu fetch recordings` leaves audio-cmn's recordings, which the
/// card plays its word from, in the data directory.
pub const DEFAULT_RECORDINGS: &str = "data/recordings/audio-cmn-24k.zip";

/// Where the pack of the window's text faces is left, in the data directory,
/// for a langdu with none built in. The number is the pack's own, so one that
/// needs a later pack does not take this for it.
pub const FONT_PACK: &str = "data/fonts/fonts-1.zip";

/// Where clips are kept between sessions.
#[must_use]
pub fn cache_dir() -> PathBuf {
    ours(|dirs| dirs.cache, ".cache")
}

/// Where this session is written down.
#[must_use]
pub fn state_dir() -> PathBuf {
    ours(|dirs| dirs.state, ".local/state")
}

/// Where the settings file is kept.
#[must_use]
pub fn config_dir() -> PathBuf {
    ours(|dirs| dirs.config, ".config")
}

/// Where what a reader brought in is kept: the dictionaries they imported,
/// and what `langdu fetch` downloads.
///
/// Under test, a directory of the test process's own, empty until a test
/// writes to it: what a reader has fetched is no test's business.
#[must_use]
pub fn data_dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("langdu-tests-{}", std::process::id()));
    }
    ours(|dirs| dirs.data, ".local/share")
}

/// `path` as a setting means it: as it is when absolute, else in the data
/// directory, wherever the reader was started.
#[must_use]
pub fn in_data(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    if path.is_absolute() {
        path.to_owned()
    } else {
        data_dir().join(path)
    }
}

/// `path` as it would be written in the settings: relative when it is in
/// the data directory. What a cache keys by, so a voice where the fetch left
/// it keeps one key wherever the data directory is.
#[must_use]
pub fn as_written(path: &Path) -> &Path {
    path.strip_prefix(data_dir()).unwrap_or(path)
}

/// The platform's directories, each with our own folder in it.
struct Bases {
    data: PathBuf,
    cache: PathBuf,
    state: PathBuf,
    config: PathBuf,
}

/// Our directory of one kind, or `fallback`, relative, where the platform
/// names no home at all.
fn ours(which: impl FnOnce(Bases) -> PathBuf, fallback: &str) -> PathBuf {
    bases().map_or_else(|| PathBuf::from(fallback).join(OURS), which)
}

/// The folder of ours in each of the platform's.
const OURS: &str = "langdu";

/// The XDG directories, each variable taken only when absolute, as the
/// convention says, and `$HOME` carrying the rest.
#[cfg(not(any(windows, target_os = "macos")))]
fn bases() -> Option<Bases> {
    let xdg = etcetera::base_strategy::Xdg::new().ok()?;
    Some(Bases {
        data: xdg.data_dir().join(OURS),
        cache: xdg.cache_dir().join(OURS),
        state: xdg.state_dir()?.join(OURS),
        config: xdg.config_dir().join(OURS),
    })
}

/// The local application data folder for all but the settings, which roam:
/// the roaming folder is no place for gigabytes of models.
#[cfg(windows)]
fn bases() -> Option<Bases> {
    let windows = etcetera::base_strategy::Windows::new().ok()?;
    let local = windows.cache_dir().join(OURS);
    Some(Bases {
        cache: local.join("cache"),
        state: local.join("state"),
        data: local,
        config: windows.config_dir().join(OURS),
    })
}

/// Application Support for all but the cache, the settings among them:
/// `Preferences` is for property lists.
#[cfg(target_os = "macos")]
fn bases() -> Option<Bases> {
    let apple = etcetera::base_strategy::Apple::new().ok()?;
    let support = apple.data_dir().join(OURS);
    Some(Bases {
        cache: apple.cache_dir().join(OURS),
        state: support.join("state"),
        config: support.clone(),
        data: support,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    /// On Linux the directories are the XDG ones: a variable when it is
    /// absolute, else under `$HOME`.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_xdg_directories_are_what_they_were() {
        let home = std::env::home_dir().expect("a home");
        let xdg = |variable: &str, fallback: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
                .join("langdu")
        };

        assert_eq!(super::cache_dir(), xdg("XDG_CACHE_HOME", ".cache"));
        assert_eq!(super::state_dir(), xdg("XDG_STATE_HOME", ".local/state"));
        assert_eq!(super::config_dir(), xdg("XDG_CONFIG_HOME", ".config"));
        let data = super::ours(|dirs| dirs.data, ".local/share");
        assert_eq!(data, xdg("XDG_DATA_HOME", ".local/share"));
    }
}

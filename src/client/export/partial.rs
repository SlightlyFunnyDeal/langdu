//! The file an export writes before it is finished: one of its own, locked
//! for as long as it is written, so that the next export to the same place
//! can tell one left behind from one still being written.

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::client::files::{create_locked, remove_if_dead};

/// What an export is called before it is finished, after its target's name
/// and whose it is.
const PARTIAL: &str = ".part";

/// Starts the file an export to `to` writes, removing what earlier ones
/// left beside it. Other exports leave it be for as long as the file
/// answered is open.
///
/// # Errors
///
/// The file could not be made.
pub(super) fn start_partial(to: &Path) -> io::Result<(File, PathBuf)> {
    reap_stale(to);
    let partial = partial_of(to);
    Ok((create_locked(&partial)?, partial))
}

/// A name beside `to` for one export's file, which no other export gets:
/// the process, and how many it has started.
pub(super) fn partial_of(to: &Path) -> PathBuf {
    static STARTED: AtomicU32 = AtomicU32::new(0);
    let pid = std::process::id();
    let nth = STARTED.fetch_add(1, Ordering::Relaxed);
    to.with_added_extension(format!("{pid}-{nth}{PARTIAL}"))
}

/// Removes what exports to `to` that never finished left beside it. One
/// still being written stays, and so does one that cannot be told from it.
fn reap_stale(to: &Path) {
    let Some(name) = to.file_name().and_then(OsStr::to_str) else {
        return;
    };
    let dir = to
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if is_partial_of(name, &entry.file_name()) {
            remove_if_dead(&entry.path());
        }
    }
}

/// Whether `file` is named as [`partial_of`] names an export to `name`,
/// and not as a browser names a download of it.
fn is_partial_of(name: &str, file: &OsStr) -> bool {
    let owner = file.to_str().and_then(|file| {
        file.strip_prefix(name)?
            .strip_prefix('.')?
            .strip_suffix(PARTIAL)?
            .split_once('-')
    });
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    owner.is_some_and(|(pid, nth)| is_number(pid) && is_number(nth))
}

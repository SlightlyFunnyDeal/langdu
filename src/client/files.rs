//! A file written whole or not at all, so one read later is either the new
//! one or the old one, never half of one.
//!
//! A link at a file's path is replaced rather than followed, so a caller
//! that must keep one resolves it first, as the settings do.
//!
//! One too large or too slow for that is written under a name of its own
//! and held locked until it is finished, which tells it from one whose
//! writer is gone.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

/// What a file is called before it is finished.
pub(crate) const PARTIAL: &str = "partial";

/// Reads a file back as it was written.
pub(crate) fn read_bytes(at: &Path) -> Option<Vec<u8>> {
    std::fs::read(at).ok()
}

/// Writes a file through [`write_whole`], answering whether it is there to
/// be read.
pub(crate) fn write_bytes(at: &Path, bytes: &[u8]) -> bool {
    write_whole(at, bytes).is_ok()
}

/// Writes `bytes` at `at` whole or not at all, making its directory where
/// there is none: beside its name, as a `.partial`, and moved onto it. The
/// file keeps the permissions of the one it replaces. It is replaced, not
/// written into, so one hard-linked elsewhere parts from its twin.
///
/// # Errors
///
/// `at` names no file in a directory, or the directory cannot be made, or
/// the file cannot be written or moved; the file at `at` is then as it was,
/// and the `.partial` is gone.
pub(crate) fn write_whole(at: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = at.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let partial = at.with_extension(PARTIAL);
    write_as(&partial, bytes, at)
        .and_then(|()| std::fs::rename(&partial, at))
        // Nothing sweeps a directory that is not the cache's.
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&partial);
        })
}

/// Writes `bytes` at `partial`, made afresh with the permissions of the
/// file at `replacing` where there is one: a private file is never
/// readable beside itself, not even while it is empty.
fn write_as(partial: &Path, bytes: &[u8], replacing: &Path) -> io::Result<()> {
    let was = std::fs::metadata(replacing)
        .map(|was| was.permissions())
        .ok();
    // One a write cut short left could be open in someone else's hands.
    let _ = std::fs::remove_file(partial);
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if let Some(was) = &was {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(was.mode() & 0o777);
    }
    let mut file = options.open(partial)?;
    if let Some(was) = was {
        // Exactly as they were, past what the umask let the open give; a
        // file system that keeps no permissions still keeps the bytes.
        let _ = file.set_permissions(was);
    }
    file.write_all(bytes)
}

/// Makes the file at `at`, empty and locked for as long as it is open, so
/// that [`remove_if_dead`] leaves it be. A file system with no locks still
/// gives the file, and nothing is ever removed from it.
///
/// # Errors
///
/// The file cannot be made.
pub(crate) fn create_locked(at: &Path) -> io::Result<File> {
    let mut options = File::options();
    // Read as well, for a caller to read back what it wrote: where a lock is
    // mandatory, as on Windows, another handle is refused.
    options.read(true).write(true).create(true).truncate(true);
    let file = options.open(at)?;
    let _ = file.lock();
    Ok(file)
}

/// Removes the file at `at`, one [`create_locked`] made, unless its writer
/// may still be at it: one that is unlocked and empty may have been made a
/// moment ago.
pub(crate) fn remove_if_dead(at: &Path) {
    let Ok(file) = File::options().write(true).open(at) else {
        return;
    };
    if file.try_lock().is_ok() && file.metadata().is_ok_and(|about| about.len() > 0) {
        let _ = std::fs::remove_file(at);
    }
}

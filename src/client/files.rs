//! The files a reader keeps: settings, places, words, copies, news and
//! dictionaries are all read and written through here, which
//! `scripts/check-modules.sh` holds the client and the interface to.
//!
//! A file is written whole or not at all, so one read later is either the
//! new one or the old one, never half of one. A link at its path is
//! replaced rather than followed, so a caller that must keep one resolves
//! it first, as the settings do.
//!
//! One too large or too slow for that is written under a name of its own
//! and held locked until it is finished, which tells it from one whose
//! writer is gone.

use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use web_time::SystemTime;

#[cfg(test)]
mod shelf;

/// What a file is called before it is finished.
pub(crate) const PARTIAL: &str = "partial";

/// The file at `at`, whole.
///
/// # Errors
///
/// It cannot be read; one that is not there is [`io::ErrorKind::NotFound`].
pub(crate) fn read(at: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(at)
}

/// The text the file at `at` holds.
///
/// # Errors
///
/// As [`read`], or it is not UTF-8.
pub(crate) fn read_text(at: &Path) -> io::Result<String> {
    std::fs::read_to_string(at)
}

/// The text the file at `at` holds, to be written back: refused where the
/// file is read-only, which replacing it would otherwise pass over.
///
/// # Errors
///
/// As [`read_text`], or it cannot be written.
pub(crate) fn read_writable(at: &Path) -> io::Result<String> {
    let opened = File::options().read(true).write(true).open(at);
    opened.and_then(io::read_to_string)
}

/// The file at `at`, to be read in part or in its own order.
///
/// # Errors
///
/// It cannot be opened.
pub(crate) fn open(at: &Path) -> io::Result<impl Read + Seek + Send + use<>> {
    File::open(at)
}

/// Whether anything is at `at`.
pub(crate) fn exists(at: &Path) -> bool {
    at.exists()
}

/// When the file at `at` was last written, where that is known.
pub(crate) fn modified(at: &Path) -> Option<SystemTime> {
    std::fs::metadata(at).ok()?.modified().ok()
}

/// What is in the directory at `dir`, in no order: nothing, where there is
/// no such directory.
pub(crate) fn list(dir: &Path) -> Vec<PathBuf> {
    (std::fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .collect()
}

/// The file `at` leads to where it is a link, else `at` itself.
pub(crate) fn resolved(at: &Path) -> PathBuf {
    std::fs::canonicalize(at).unwrap_or_else(|_| at.to_owned())
}

/// The whole path of `at`, read from the working directory, or `at` itself
/// where that is not to be had.
pub(crate) fn absolute(at: &Path) -> PathBuf {
    std::path::absolute(at).unwrap_or_else(|_| at.to_owned())
}

/// Whether something else than the reader's own picker chooses a file:
/// nothing does, where it can read directories itself.
pub(crate) const fn choose() -> bool {
    false
}

/// Whether a text to start on is on its way to a reader who has read none:
/// only a page of a browser has one.
pub(crate) const fn open_first_text() -> bool {
    false
}

/// Whether the book at `at` has been asked for, to be opened once it comes:
/// never here, where a file is read from the disk. A page of a browser asks
/// for its own.
pub(crate) const fn asked_for(_: &Path) -> bool {
    false
}

/// Whether a book asked for has yet to come, which none has.
pub(crate) const fn is_awaiting_book() -> bool {
    false
}

/// Whether the reader chooses a dictionary's files in a chooser of the
/// browser's own, which this has opened: there is none here.
pub(crate) const fn choose_dictionary() -> bool {
    false
}

/// Has the browser itself download what is at a site: there is none here,
/// where every dictionary is fetched.
pub(crate) const fn download_outside(_: &str) {}

/// Whether the book at `at` is a copy kept for the reader, rather than a file
/// of their own: never, on a disk.
pub(crate) const fn keeps_book(_: &Path) -> bool {
    false
}

/// What the file at `at` is called to the reader: by its path.
pub(crate) fn called(at: &Path) -> impl std::fmt::Display {
    at.display()
}

/// Takes the file at `at` away.
///
/// # Errors
///
/// It is not there, or cannot be taken away.
pub(crate) fn remove(at: &Path) -> io::Result<()> {
    std::fs::remove_file(at)
}

/// Adds `bytes` to the end of the file at `at`, making it and its directory
/// where there is none.
///
/// # Errors
///
/// The directory cannot be made, or the file cannot be written.
pub(crate) fn append(at: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = File::options().create(true).append(true).open(at)?;
    file.write_all(bytes)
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
    write_through(&at.with_extension(PARTIAL), bytes, at)
}

/// Writes `bytes` at `at` as [`write_bytes`] does, where another langdu may be
/// writing the same file: the `.partial` is named for this write alone, so
/// neither takes the other's. One left by a process that died is the caller's
/// to sweep, nothing else being written over it.
pub(crate) fn write_shared(at: &Path, bytes: &[u8]) -> bool {
    static STARTED: AtomicU32 = AtomicU32::new(0);
    let nth = STARTED.fetch_add(1, Ordering::Relaxed);
    let own = format!("{}-{nth}.{PARTIAL}", std::process::id());
    write_through(&at.with_extension(own), bytes, at).is_ok()
}

/// Writes `bytes` at `partial`, beside `at`, and moves it onto `at`.
fn write_through(partial: &Path, bytes: &[u8], at: &Path) -> io::Result<()> {
    let dir = at.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    write_as(partial, bytes, at)
        .and_then(|()| std::fs::rename(partial, at))
        // Nothing sweeps a directory that is not the cache's.
        .inspect_err(|_| {
            let _ = std::fs::remove_file(partial);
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

/// Writes `bytes` at `at`, which the reader named, making its directory where
/// there is none.
///
/// # Errors
///
/// The directory cannot be made, or the file cannot be written.
pub(crate) fn save_out(at: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(at, bytes)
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

#[cfg(test)]
mod tests {
    use std::io::{ErrorKind, Read, Seek, SeekFrom};
    use std::path::PathBuf;

    use super::{
        append, exists, list, modified, open, read, read_text, read_writable, write_shared,
    };
    use crate::client::fixtures::temp_dir;

    /// The first line makes the file and its directory, and the next goes
    /// after it.
    #[test]
    fn what_is_appended_goes_after_what_was_there() {
        let dir = temp_dir("files-append");
        let at = dir.join("news/seen");

        append(&at, "一\n".as_bytes()).expect("the directory is made");
        append(&at, "二\n".as_bytes()).expect("the file is there");

        assert_eq!(read_text(&at).expect("the file"), "一\n二\n");
        std::fs::remove_dir_all(dir).ok();
    }

    /// Every file in a directory is listed by its whole path, and nothing
    /// in one that is not there.
    #[test]
    fn a_directory_lists_its_files_and_a_missing_one_none() {
        let dir = temp_dir("files-list");
        assert_eq!(list(&dir), Vec::<PathBuf>::new());
        let files = [dir.join("a"), dir.join("b")];
        for file in &files {
            append(file, b"x").expect("a file");
        }

        let mut listed = list(&dir);
        listed.sort();

        assert_eq!(listed, files);
        std::fs::remove_dir_all(dir).ok();
    }

    /// A file not there is told from one that will not read, since only the
    /// first may be written over.
    #[test]
    fn a_file_that_is_not_there_says_so() {
        let at = temp_dir("files-missing").join("words.tsv");

        assert!(!exists(&at) && modified(&at).is_none() && open(&at).is_err());
        for refused in [read(&at).err(), read_writable(&at).err()] {
            assert_eq!(refused.map(|why| why.kind()), Some(ErrorKind::NotFound));
        }
    }

    /// A file opened is read from where it is sought to.
    #[test]
    fn a_file_opened_is_read_in_part() {
        let dir = temp_dir("files-open");
        let at = dir.join("book");
        append(&at, b"0123456789").expect("a file");

        let mut file = open(&at).expect("the file");
        let mut end = String::new();
        file.seek(SeekFrom::End(-3)).expect("within the file");
        file.read_to_string(&mut end).expect("text");

        assert_eq!(end, "789");
        assert!(exists(&at) && modified(&at).is_some());
        std::fs::remove_dir_all(dir).ok();
    }

    /// Two langdus may keep one clip at once: neither loses its write to the
    /// other's, and what is there is one of the two, whole.
    #[test]
    fn two_writers_of_one_shared_file_both_finish() {
        let dir = temp_dir("files-shared");
        let at = dir.join("clip.opus");
        let writes = |byte: u8| {
            let bytes = vec![byte; 4096];
            (0..200).all(|_| write_shared(&at, &bytes))
        };

        let both = std::thread::scope(|threads| {
            let other = threads.spawn(|| writes(1));
            writes(2) && other.join().expect("it ends")
        });

        assert!(both, "a write was lost to the other's");
        let kept = read(&at).expect("the file");
        assert!(kept == [1; 4096] || kept == [2; 4096], "it is not whole");
        assert_eq!(list(&dir), [at], "a partial was left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

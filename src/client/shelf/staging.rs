//! Bringing a dictionary in: its files read, compiled and written beside
//! the kept ones under a name no row lists, until it is kept.

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::dictionary::{Dictionary, Imported, Layout, Named, is_companion};
use rust_i18n::t;

use super::{COMPILED, Naming, STAGING};
use crate::client::files::{create_locked, remove_if_dead};

/// How many this process has staged, which numbers the next one's file.
static STAGED: AtomicU64 = AtomicU64::new(0);

/// A dictionary compiled and written beside the kept ones under a name no
/// row lists, until it is kept; let go of unkept, its file goes with it.
/// The file is locked for as long as this is held, so that the next one
/// staged can tell it from one left behind.
#[derive(Debug)]
pub struct Staged {
    pub(super) name: String,
    pub(super) entries: usize,
    pub(super) skipped: usize,
    pub(super) path: PathBuf,
    /// The file at `path`, which no other handle can be sure of reading.
    file: File,
    pub(super) is_kept: bool,
}

impl Staged {
    /// What it is called.
    #[must_use]
    #[cfg(test)]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether its file and the one at `kept` hold the same bytes.
    pub(super) fn is_same_as(&mut self, kept: &Path) -> bool {
        let lengths = (self.file.metadata(), std::fs::metadata(kept));
        if !matches!(lengths, (Ok(ours), Ok(kept)) if ours.len() == kept.len()) {
            return false;
        }
        let mut ours = Vec::new();
        let read = self
            .file
            .rewind()
            .and_then(|()| self.file.read_to_end(&mut ours));
        read.is_ok() && std::fs::read(kept).is_ok_and(|kept| kept == ours)
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.is_kept {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Reads `files`, with the rest of a `StarDict` set found beside any one of
/// its parts, compiles the dictionary they hold, called `name` where one is
/// given and credited to `credit` where its files credit no one, and writes
/// it into `dir` staged. Touches no list, so it can run
/// anywhere, and the slow part of an import is all here.
///
/// # Errors
///
/// A file cannot be read, is no dictionary this reads, or the compiled
/// one cannot be written.
pub fn stage(
    files: &[PathBuf],
    name: Option<&str>,
    credit: Option<&str>,
    dir: &Path,
) -> Result<Staged, String> {
    let mut read = Vec::new();
    for path in with_companions(files) {
        let bytes = std::fs::read(&path).map_err(|error| {
            t!("open.unreadable", path = path.display(), error = error).into_owned()
        })?;
        read.push((file_name(&path), bytes));
    }
    let named: Vec<Named<'_>> = read
        .iter()
        .map(|(name, bytes)| Named { name, bytes })
        .collect();
    let imported = Dictionary::import(&named, name).map_err(|error| error.to_string())?;
    drop(read);
    write_staged(imported, credit, dir)
}

/// Stages the fetched dictionary at `file` as [`stage`] does, named, credited
/// and read as `naming` says.
///
/// # Errors
///
/// As [`stage`].
pub fn stage_as(file: &Path, naming: &Naming<'_>, dir: &Path) -> Result<Staged, String> {
    match naming.layout {
        Some(layout) => stage_delimited(file, layout, naming, dir),
        None => stage(&[file.to_owned()], naming.name, naming.credit, dir),
    }
}

/// Reads `file`, laid out as `layout` says, and stages it as [`stage`]
/// does, named and credited as `naming` says.
fn stage_delimited(
    file: &Path,
    layout: Layout,
    naming: &Naming<'_>,
    dir: &Path,
) -> Result<Staged, String> {
    let bytes = std::fs::read(file).map_err(|error| {
        t!("open.unreadable", path = file.display(), error = error).into_owned()
    })?;
    let name = naming.name.map_or_else(|| file_name(file), str::to_owned);
    let imported =
        Dictionary::import_delimited(&bytes, &name, layout).map_err(|error| error.to_string())?;
    drop(bytes);
    write_staged(imported, naming.credit, dir)
}

/// Writes `imported` into `dir` staged, credited to `credit` where it
/// credits no one, removing what an interrupted one left there.
fn write_staged(imported: Imported, credit: Option<&str>, dir: &Path) -> Result<Staged, String> {
    let mut dictionary = imported.dictionary;
    if let Some(credit) = credit {
        dictionary.credit_unless_given(credit);
    }
    let staging = STAGED.fetch_add(1, Ordering::Relaxed);
    let process = std::process::id();
    let path = dir.join(format!("{STAGING}{process}-{staging}.{COMPILED}"));
    let unwritable = |error: std::io::Error| {
        t!("dict.unwritable", path = path.display(), error = error).into_owned()
    };
    std::fs::create_dir_all(dir).map_err(unwritable)?;
    remove_left_behind(dir);
    // Before the file is made: one left behind empty is never removed.
    let compiled = dictionary.compiled();
    let file = create_locked(&path).map_err(unwritable)?;
    // Made before the write, so that one cut short takes its file with it.
    let mut staged = Staged {
        name: dictionary.name().to_owned(),
        entries: dictionary.entry_count(),
        skipped: imported.skipped,
        path: path.clone(),
        file,
        is_kept: false,
    };
    staged.file.write_all(&compiled).map_err(unwritable)?;
    Ok(staged)
}

/// Removes the files in `dir` staged by a process that ended before it kept
/// or let go of them.
fn remove_left_behind(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(STAGING) {
            remove_if_dead(&entry.path());
        }
    }
}

/// `files`, and every file beside one of them that is another part of its
/// `StarDict` set.
fn with_companions(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut all = files.to_vec();
    for picked in files {
        let picked_name = file_name(picked);
        // Only a StarDict part has companions, and it is one of its own.
        if !is_companion(&picked_name, &picked_name) {
            continue;
        }
        let dir = picked
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let Ok(beside) = std::fs::read_dir(dir) else {
            continue;
        };
        for path in beside.flatten().map(|entry| entry.path()) {
            let name = file_name(&path);
            if is_companion(&picked_name, &name) && !all.iter().any(|held| file_name(held) == name)
            {
                all.push(path);
            }
        }
    }
    all
}

/// What a file is called, without the directories above it.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

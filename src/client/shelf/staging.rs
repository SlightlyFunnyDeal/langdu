//! Bringing a dictionary in: its files read, compiled and set beside the kept
//! ones, until it is kept.

use std::path::{Path, PathBuf};

use crate::dictionary::{Dictionary, Named, is_companion};
use rust_i18n::t;

use super::Naming;
use waiting::Waiting;

#[cfg_attr(target_arch = "wasm32", path = "staging/apart/page.rs")]
pub mod apart;
#[cfg_attr(target_arch = "wasm32", path = "staging/waiting/page.rs")]
mod waiting;

/// A dictionary compiled.
#[derive(Debug)]
pub struct Compiled {
    /// What it is called.
    pub name: String,
    /// How many entries it holds.
    pub entries: usize,
    /// How many of its entries were left out as ragged.
    pub skipped: usize,
    /// What its file is to hold.
    pub bytes: Vec<u8>,
}

/// A dictionary compiled and waiting where no row lists it, until it is kept;
/// let go of unkept, it leaves nothing.
#[derive(Debug)]
pub struct Staged {
    pub(super) name: String,
    pub(super) entries: usize,
    pub(super) skipped: usize,
    /// Where it is to be kept.
    pub(super) dir: PathBuf,
    pub(super) waiting: Waiting,
}

impl Staged {
    /// `compiled`, to be kept in `dir`.
    ///
    /// # Errors
    ///
    /// It cannot be written there.
    fn of(compiled: Compiled, dir: &Path) -> Result<Self, String> {
        Ok(Self {
            name: compiled.name,
            entries: compiled.entries,
            skipped: compiled.skipped,
            dir: dir.to_owned(),
            waiting: Waiting::start(compiled.bytes, dir)?,
        })
    }

    /// What it is called.
    #[must_use]
    #[cfg(test)]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Reads `files`, with the rest of a `StarDict` set found beside any one of
/// its parts, compiles the dictionary they hold, called `name` where one is
/// given, and stages it to be kept in `dir`. Touches no list, so it can run
/// anywhere, and the slow part of an import is all here.
///
/// # Errors
///
/// A file cannot be read, is no dictionary this reads, or the compiled
/// one cannot be written.
pub fn stage(files: &[PathBuf], name: Option<&str>, dir: &Path) -> Result<Staged, String> {
    let naming = Naming {
        name,
        ..Naming::default()
    };
    Staged::of(compile(read(&with_companions(files))?, &naming)?, dir)
}

/// Stages the fetched dictionary at `file` as [`stage`] does, named, credited
/// and read as `naming` says.
///
/// # Errors
///
/// As [`stage`].
pub fn stage_as(file: &Path, naming: &Naming<'_>, dir: &Path) -> Result<Staged, String> {
    Staged::of(compile(read(&[file.to_owned()])?, naming)?, dir)
}

/// Compiles the dictionary `files` hold, each by its name, called, credited
/// and read as `naming` says.
///
/// # Errors
///
/// They hold no dictionary this reads.
pub fn compile(files: Vec<(String, Vec<u8>)>, naming: &Naming<'_>) -> Result<Compiled, String> {
    let imported = if let (Some(layout), Some((file, bytes))) = (naming.layout, files.first()) {
        Dictionary::import_delimited(bytes, naming.name.unwrap_or(file), layout)
    } else {
        let named: Vec<Named<'_>> = (files.iter())
            .map(|(name, bytes)| Named { name, bytes })
            .collect();
        Dictionary::import(&named, naming.name)
    };
    let imported = imported.map_err(|error| error.to_string())?;
    drop(files);
    let mut dictionary = imported.dictionary;
    if let Some(credit) = naming.credit {
        dictionary.credit_unless_given(credit);
    }
    Ok(Compiled {
        name: dictionary.name().to_owned(),
        entries: dictionary.entry_count(),
        skipped: imported.skipped,
        bytes: dictionary.compiled(),
    })
}

/// The files at `paths`, each by its name.
fn read(paths: &[PathBuf]) -> Result<Vec<(String, Vec<u8>)>, String> {
    (paths.iter())
        .map(|path| match std::fs::read(path) {
            Ok(bytes) => Ok((file_name(path), bytes)),
            Err(error) => {
                Err(t!("open.unreadable", path = path.display(), error = error).into_owned())
            }
        })
        .collect()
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

//! The dictionaries a reader looks words up in: CC-CEDICT, and those they
//! imported, in the order `config.toml` lists them under `[[dictionaries]]`.
//!
//! An imported dictionary is kept compiled in the data directory, so the
//! file it came from can be moved or deleted once it is in.

use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::dictionary::{CEDICT, Dictionary, Layout, Summary};
use rust_i18n::t;

use crate::client::files;
use crate::client::paths::data_dir;
use crate::client::settings::{Settings, write_shelf};

mod loading;
mod staging;

pub use self::loading::load_reader;
pub use self::staging::{Staged, stage, stage_as};

/// What a compiled dictionary is called on disk.
const COMPILED: &str = "ldict";
/// The directory under the data directory compiled dictionaries are kept in.
const DICTIONARIES: &str = "dictionaries";
/// What a staged dictionary's file is called, with the process staging it and
/// its number there: an import and a fetch may each be staging one, and the
/// name is one no kept file has.
const STAGING: &str = ".importing-";
/// What a file name is made of when a dictionary's name gives nothing.
const UNNAMED: &str = "dictionary";

/// One row of the list: a dictionary, and whether a card offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelved {
    /// What it is called on a card, and what names it in the list.
    pub name: String,
    /// Its compiled file, under the dictionaries directory; none for
    /// CC-CEDICT, built in, or read from `paths.dictionary` where it is set.
    pub file: Option<String>,
    /// Whether its entries reach a card and its headwords the lexicon.
    pub is_enabled: bool,
    /// What `langdu fetch` wrote it as, which alone may take another
    /// release's place; none for a dictionary the reader imported.
    pub fetched: Option<String>,
}

impl Shelved {
    /// CC-CEDICT's row.
    #[must_use]
    pub fn cedict(is_enabled: bool) -> Self {
        Self {
            name: CEDICT.to_owned(),
            file: None,
            is_enabled,
            fetched: None,
        }
    }

    /// Whether this row is CC-CEDICT's.
    #[must_use]
    pub const fn is_cedict(&self) -> bool {
        self.file.is_none()
    }
}

/// What each row of `shelf` is called, which is the order a reader is asked
/// to answer in.
#[must_use]
pub fn names(shelf: &[Shelved]) -> Vec<&str> {
    shelf.iter().map(|row| row.name.as_str()).collect()
}

/// What the dictionary `row` lists holds, read from the head of its
/// compiled file in `dir`, so the dictionary is not loaded; none for
/// CC-CEDICT or a file that will not read.
#[must_use]
pub fn details(row: &Shelved, dir: &Path) -> Option<Details> {
    let mut file = files::open(&dir.join(row.file.as_ref()?)).ok()?;
    let bytes = file.seek(SeekFrom::End(0)).ok()?;
    file.rewind().ok()?;
    let Summary { credit, entries } = Dictionary::summary_in(&mut file).ok()?;
    Some(Details {
        entries,
        bytes,
        credit,
    })
}

/// What a dictionary on the list holds, as the Dictionaries tab says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    /// How many entries.
    pub entries: usize,
    /// The size of its compiled file.
    pub bytes: u64,
    /// Whom it is credited to, where its format gave a credit.
    pub credit: Option<String>,
}

/// Where compiled dictionaries are kept.
#[must_use]
pub fn dictionaries_dir() -> PathBuf {
    data_dir().join(DICTIONARIES)
}

/// The list as a reader sees it: what the file lists, with CC-CEDICT first
/// where it does not list CC-CEDICT, which is every file that lists none.
/// The settings file is read through this, so every list held is one.
#[must_use]
pub fn listed(mut shelf: Vec<Shelved>) -> Vec<Shelved> {
    if !shelf.iter().any(Shelved::is_cedict) {
        shelf.insert(0, Shelved::cedict(true));
    }
    shelf
}

/// A dictionary imported and kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// What it is called.
    pub name: String,
    /// How many entries it holds.
    pub entries: usize,
    /// How many of its entries were left out as ragged.
    pub skipped: usize,
    /// Where it is kept.
    pub path: PathBuf,
    /// Its file's name, which its row lists.
    file: String,
}

impl Added {
    /// What the reader is told of it.
    #[must_use]
    pub fn message(&self) -> String {
        t!(
            "cli.dict.imported",
            name = self.name,
            entries = self.entries,
            skipped = self.skipped,
            path = self.path.display()
        )
        .into_owned()
    }

    /// Its row on the list, enabled, recorded as `fetched` where a fetch
    /// wrote it.
    #[must_use]
    pub fn row(&self, fetched: Option<&str>) -> Shelved {
        Shelved {
            name: self.name.clone(),
            file: Some(self.file.clone()),
            is_enabled: true,
            fetched: fetched.map(str::to_owned),
        }
    }
}

/// Imports the dictionary `files` hold, keeps it compiled in `dir`, and adds
/// it to the end of the list in `config`, enabled.
///
/// # Errors
///
/// What [`stage`] or [`keep`] refused, or the list cannot be written.
pub fn import(
    files: &[PathBuf],
    name: Option<&str>,
    settings: &Settings,
    config: &Path,
    dir: &Path,
) -> Result<Added, String> {
    list(
        stage(files, name, None, dir)?,
        &mut settings.dictionaries.clone(),
        config,
        None,
    )
}

/// Keeps `staged` and adds it to the end of `shelf`, enabled and recorded as
/// `fetched` where a fetch wrote it, writing the list to `config`.
fn list(
    staged: Staged,
    shelf: &mut Vec<Shelved>,
    config: &Path,
    fetched: Option<&str>,
) -> Result<Added, String> {
    let added = keep(staged, shelf)?;
    shelf.push(added.row(fetched));
    write_shelf(config, shelf)?;
    Ok(added)
}

/// What putting a fetched dictionary on the shelf did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shelving {
    /// It was compiled and listed.
    Added(Added),
    /// The shelf listed it already, compiled from another release, which
    /// this one took the place of, keeping its row.
    Replaced(String),
    /// The shelf listed it already, compiled the same, and it was left as
    /// it is.
    Listed(String),
}

impl Shelving {
    /// What the reader is told of it.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Added(added) => added.message(),
            Self::Replaced(name) => t!("download.replaced", name = name).into_owned(),
            Self::Listed(name) => t!("download.listed", name = name).into_owned(),
        }
    }
}

/// What a fetch lists a dictionary as, where its file says otherwise or
/// nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Naming<'a> {
    /// The fetch that lists it, which its row records.
    pub fetch: &'a str,
    /// What it is called, in place of what its file calls it.
    pub name: Option<&'a str>,
    /// Whom it is credited to, where its file credits no one.
    pub credit: Option<&'a str>,
    /// How its columns are read, where it is published as delimited text,
    /// which its file's name does not say.
    pub layout: Option<Layout>,
}

/// Compiles the dictionary at `file` into `dir`, named and credited as
/// `naming` says, and adds it to the end of `shelf`, enabled and recorded as
/// `naming`'s fetch, writing the list to `config`. A dictionary `shelf` lists
/// by its name already, as a fetch run again finds, is no failure. One this
/// same fetch listed, compiled differently now from another release, takes
/// the place of its file and keeps its row; the same compile, or a row the
/// reader listed themselves under that name, is left as it is. `shelf` is the
/// list as it stands after, so a second dictionary shelved in the same run
/// keeps the first.
///
/// # Errors
///
/// What [`stage`] or [`keep`] refused, or a file or the list cannot be
/// written.
pub fn shelve(
    file: &Path,
    naming: Naming<'_>,
    shelf: &mut Vec<Shelved>,
    config: &Path,
    dir: &Path,
) -> Result<Shelving, String> {
    let mut staged = stage_as(file, &naming, dir)?;
    let Some(row) = shelf.iter().find(|row| row.name == staged.name) else {
        return list(staged, shelf, config, Some(naming.fetch)).map(Shelving::Added);
    };
    let name = std::mem::take(&mut staged.name);
    let is_this_fetches_own = row.fetched.as_deref() == Some(naming.fetch);
    let kept = row.file.as_ref().map(|file| dir.join(file));
    let Some(kept) = kept.filter(|_| is_this_fetches_own) else {
        // A row the reader listed, or CC-CEDICT's, which no fetch replaces.
        return Ok(Shelving::Listed(name));
    };
    if staged.is_same_as(&kept) {
        return Ok(Shelving::Listed(name));
    }
    files::rename(&staged.path, &kept).map_err(|error| {
        t!("dict.unwritable", path = kept.display(), error = error).into_owned()
    })?;
    staged.is_kept = true;
    Ok(Shelving::Replaced(name))
}

/// Why a dictionary called `name` cannot go on `shelf`, if it cannot: a
/// name names one dictionary.
///
/// # Errors
///
/// `shelf` lists the name already.
pub fn refuse_listed(shelf: &[Shelved], name: &str) -> Result<(), String> {
    if shelf.iter().any(|row| row.name == name) {
        Err(t!("dict.exists", name = name).into_owned())
    } else {
        Ok(())
    }
}

/// Keeps `staged` under a file name of its own beside it, unless `shelf`
/// already lists its name, and answers what was kept for the caller to
/// list. A refused one is let go of.
///
/// # Errors
///
/// The name is listed, or the file cannot be moved into place.
pub fn keep(mut staged: Staged, shelf: &[Shelved]) -> Result<Added, String> {
    refuse_listed(shelf, &staged.name)?;
    let dir = staged.path.parent().unwrap_or(Path::new(".")).to_owned();
    let file = free_name(&dir, &staged.name);
    let path = dir.join(&file);
    files::rename(&staged.path, &path).map_err(|error| {
        t!("dict.unwritable", path = path.display(), error = error).into_owned()
    })?;
    staged.is_kept = true;
    Ok(Added {
        name: std::mem::take(&mut staged.name),
        entries: staged.entries,
        skipped: staged.skipped,
        path,
        file,
    })
}

/// The list with `name` taken off it, kept in `config` where there is one,
/// and its compiled file deleted from `dir`. CC-CEDICT cannot be taken off,
/// only disabled, so asking leaves the list as it was.
///
/// # Errors
///
/// The list cannot be written.
pub fn remove(
    name: &str,
    shelf: &[Shelved],
    config: Option<&Path>,
    dir: &Path,
) -> Result<Vec<Shelved>, String> {
    let mut shelf = shelf.to_vec();
    let Some(at) = shelf
        .iter()
        .position(|row| row.name == name && !row.is_cedict())
    else {
        return Ok(shelf);
    };
    let row = shelf.remove(at);
    if let Some(config) = config {
        write_shelf(config, &shelf)?;
        if let Some(file) = row.file {
            let _ = files::remove(&dir.join(file));
        }
    }
    Ok(shelf)
}

/// A file name in `dir` for a dictionary called `name`: its letters and
/// digits, in any script, with a number after it where that is taken.
fn free_name(dir: &Path, name: &str) -> String {
    let mut stem: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    stem = stem
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if stem.is_empty() {
        UNNAMED.clone_into(&mut stem);
    }
    let mut candidate = format!("{stem}.{COMPILED}");
    let mut number = 2;
    while files::exists(&dir.join(&candidate)) {
        candidate = format!("{stem}-{number}.{COMPILED}");
        number += 1;
    }
    candidate
}

#[cfg(test)]
mod tests;

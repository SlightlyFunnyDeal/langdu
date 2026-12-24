//! A dictionary read from the archive it is published in, without unpacking
//! it: a zip of the ministry's workbook, or a zip or bzip2'd tar of one
//! `StarDict` set, as Dharma Drum and others publish theirs.
//!
//! What a Mac packs beside the files (`__MACOSX/`, `._` resource forks) is
//! passed over, so it is never taken for a part of the set.

use std::io::{Cursor, Read};

use crate::dictionary::error::Error;
use crate::dictionary::import::{Imported, Named};
use crate::dictionary::{moe, stardict};

/// What names a `StarDict` set.
const IFO: &str = "ifo";
/// What the ministry's workbook is, and what one holds when the zip is one.
const WORKBOOK: &str = "xlsx";
const SHEETS: &str = "xl/";

/// Imports the dictionary a zip holds, or is: the ministry's workbook, or
/// one `StarDict` set.
///
/// # Errors
///
/// The zip does not read, or holds neither a workbook nor exactly one
/// `.ifo`, or what it holds is refused by its reader.
pub fn zip(file: Named<'_>) -> Result<Imported, Error> {
    let unreadable =
        |why: &dyn std::fmt::Display| Error::Unreadable(format!("{}: {why}", file.name));
    let mut archive =
        zip::ZipArchive::new(Cursor::new(file.bytes)).map_err(|why| unreadable(&why))?;
    let holds_workbook = archive.file_names().any(|name| {
        name.is_ok_and(|name| has_extension(&name, WORKBOOK) || name.starts_with(SHEETS))
    });
    if holds_workbook {
        return moe::import(file);
    }
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|why| unreadable(&why))?;
        let name = entry
            .name()
            .map(|name| name.to_string())
            .unwrap_or_default();
        if !entry.is_file() || is_resource_fork(&name) {
            continue;
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|why| unreadable(&why))?;
        entries.push((name, bytes));
    }
    stardict_in(file.name, &entries)
}

/// Imports the one `StarDict` set a bzip2'd tar holds.
///
/// # Errors
///
/// The archive does not read, holds no `.ifo` or more than one, or its set
/// is refused.
pub fn tar_bz2(file: Named<'_>) -> Result<Imported, Error> {
    let unreadable =
        |why: &dyn std::fmt::Display| Error::Unreadable(format!("{}: {why}", file.name));
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(file.bytes));
    let mut entries = Vec::new();
    for entry in archive.entries().map_err(|why| unreadable(&why))? {
        let mut entry = entry.map_err(|why| unreadable(&why))?;
        let name = entry
            .path()
            .map_err(|why| unreadable(&why))?
            .to_string_lossy()
            .into_owned();
        if !entry.header().entry_type().is_file() || is_resource_fork(&name) {
            continue;
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|why| unreadable(&why))?;
        entries.push((name, bytes));
    }
    stardict_in(file.name, &entries)
}

/// The one `StarDict` set among `entries`, read from them.
fn stardict_in(archive: &str, entries: &[(String, Vec<u8>)]) -> Result<Imported, Error> {
    let named: Vec<Named<'_>> = entries
        .iter()
        .map(|(name, bytes)| Named { name, bytes })
        .collect();
    let sets: Vec<Named<'_>> = named
        .iter()
        .copied()
        .filter(|file| has_extension(file.name, IFO))
        .collect();
    match sets.as_slice() {
        [ifo] => stardict::import(*ifo, &named),
        found => Err(Error::Unsupported(format!(
            "{archive} holds {} StarDict .ifo files, where a dictionary's archive holds one, \
             or the ministry's workbook",
            found.len()
        ))),
    }
}

fn has_extension(name: &str, extension: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|held| held.eq_ignore_ascii_case(extension))
}

/// Whether `name` is what a Mac packs beside a file: its `__MACOSX/` folder
/// or a `._` resource fork.
fn is_resource_fork(name: &str) -> bool {
    name.split(['/', '\\'])
        .any(|part| part == "__MACOSX" || part.starts_with("._"))
}

#[cfg(test)]
mod tests;

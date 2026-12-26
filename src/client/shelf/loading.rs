//! The shelf read into a reader: CC-CEDICT, kept compiled once it is
//! parsed, and each enabled dictionary, every one on a thread of its own.

use std::path::Path;
use std::sync::mpsc;

use rust_i18n::t;

use crate::client::files::{self, write_bytes};
use crate::client::shelf::{COMPILED, Shelved, listed};
use crate::common::command::IN_A_PAGE;
use crate::dictionary::{CEDICT, Dictionary, built_in_cedict, built_in_cedict_date};
use crate::reader::Reader;

/// The folder under the cache the CC-CEDICT built in is kept compiled in,
/// named by its snapshot's date: a folder of its own, beside the clips.
const KEPT_CEDICT: &str = "cedict";

/// Reads CC-CEDICT, from `cedict` or else the one built in, kept compiled
/// in `cache` where there is one, and every enabled dictionary `shelf` lists
/// from `dir`, before
/// a frontend starts, so a failure reaches the shell rather than a screen
/// that is about to close. A disabled one is not read at all, and one that
/// will not load is left out and said, rather than costing the reader every
/// other.
///
/// # Errors
///
/// CC-CEDICT cannot be read or holds no dictionary.
pub fn load_reader(
    cedict: Option<&Path>,
    shelf: &[Shelved],
    dir: &Path,
    cache: Option<&Path>,
) -> Result<(Reader, Vec<String>), String> {
    let shelf = listed(shelf.to_vec());
    let (reader, failed) = gather(&shelf, cedict, dir, cache)?;
    let left_out = shelf
        .iter()
        .zip(failed)
        .filter_map(|(row, error)| {
            Some(t!("open.dictionary-left-out", name = row.name, error = error?).into_owned())
        })
        .collect();
    Ok((reader, left_out))
}

/// Loads each dictionary `shelf` reads on a thread of its own and gathers
/// them into a reader as they arrive. Beside it comes each row's error, if
/// it would not load, at the row's own place, so what is said keeps shelf
/// order; a CC-CEDICT that will not load fails it with its own error.
fn gather(
    shelf: &[Shelved],
    cedict: Option<&Path>,
    dir: &Path,
    cache: Option<&Path>,
) -> Result<(Reader, Vec<Option<String>>), String> {
    // `listed` gave the shelf its CC-CEDICT row.
    let cedict_at = shelf
        .iter()
        .position(Shelved::is_cedict)
        .unwrap_or_default();
    let is_cedict_enabled = shelf.get(cedict_at).is_some_and(|row| row.is_enabled);
    let mut failed = vec![None; shelf.len()];
    let reader = std::thread::scope(|scope| {
        let (send, arrived) = mpsc::channel();
        for (at, row) in shelf.iter().enumerate() {
            // A second CC-CEDICT row is one too many: the first places it.
            if at == cedict_at || (row.is_enabled && !row.is_cedict()) {
                let send = send.clone();
                // The receiver is read until every sender is gone: no send fails.
                let read = move || drop(send.send((at, load(row, cedict, dir, cache))));
                if IN_A_PAGE {
                    // A page has no other thread to read it on.
                    read();
                } else {
                    scope.spawn(read);
                }
            }
        }
        drop(send);
        let arrivals = arrived.into_iter().filter_map(|(at, loaded)| match loaded {
            Ok(dictionary) => Some((at, dictionary)),
            Err(error) => {
                failed[at] = Some(error);
                None
            }
        });
        Reader::gathered(cedict_at, is_cedict_enabled, arrivals)
    });
    tracing::info!("the segmenter was built");
    let reader = reader.ok_or_else(|| failed[cedict_at].take().unwrap_or_default())?;
    Ok((reader, failed))
}

/// The dictionary `row` lists: CC-CEDICT from `cedict`, or else the one
/// built in, kept compiled in `cache` where there is one, and any other from
/// its file in `dir`, named by the row.
fn load(
    row: &Shelved,
    cedict: Option<&Path>,
    dir: &Path,
    cache: Option<&Path>,
) -> Result<Dictionary, String> {
    let Some(file) = &row.file else {
        return cedict.map_or_else(|| built_in(cache), named_cedict);
    };
    let mut dictionary = compiled(&dir.join(file))?;
    dictionary.rename(&row.name);
    Ok(dictionary)
}

/// The CC-CEDICT built in, compiled once into `cache` under its snapshot's
/// date and read from there after: a file that is missing or will not read
/// is made again from the snapshot. With no cache, it is parsed and kept
/// nowhere.
fn built_in(cache: Option<&Path>) -> Result<Dictionary, String> {
    let kept = cache
        .zip(built_in_cedict_date())
        .map(|(cache, date)| cache.join(KEPT_CEDICT).join(format!("{date}.{COMPILED}")));
    if let Some(dictionary) = kept.as_deref().and_then(|kept| compiled(kept).ok()) {
        return Ok(dictionary);
    }
    let dictionary = built_in_cedict()
        .and_then(|bytes| Dictionary::from_cedict(&bytes, CEDICT))
        .map_err(|error| t!("open.built-in-unreadable", error = error).into_owned())?;
    if let Some(kept) = kept {
        keep_compiled(&kept, &dictionary);
    }
    Ok(dictionary)
}

/// Writes CC-CEDICT compiled to `kept`, and removes what an earlier
/// snapshot left in its folder. A write that fails costs only the next start
/// the parse.
fn keep_compiled(kept: &Path, dictionary: &Dictionary) {
    if !write_bytes(kept, &dictionary.compiled()) {
        tracing::warn!(path = %kept.display(), "the built-in CC-CEDICT was not kept compiled");
        return;
    }
    for path in kept.parent().map(files::list).unwrap_or_default() {
        if path != kept
            && path
                .extension()
                .is_some_and(|extension| extension == COMPILED)
        {
            let _ = files::remove(&path);
        }
    }
}

/// The CC-CEDICT file at `cedict`, named in place of the one built in.
fn named_cedict(cedict: &Path) -> Result<Dictionary, String> {
    let bytes = files::read(cedict).map_err(|error| {
        t!(
            "open.dictionary-unreadable",
            path = cedict.display(),
            error = error
        )
        .into_owned()
    })?;
    Dictionary::from_cedict(&bytes, CEDICT)
        .map_err(|error| t!("open.unreadable", path = cedict.display(), error = error).into_owned())
}

fn compiled(path: &Path) -> Result<Dictionary, String> {
    let bytes = files::read(path).map_err(|error| error.to_string())?;
    Dictionary::from_compiled(bytes).map_err(|error| error.to_string())
}

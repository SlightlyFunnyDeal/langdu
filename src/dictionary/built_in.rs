//! CC-CEDICT as langdu ships it: MDBG's gzipped export, built into the
//! binary, and read wherever no file is named in its place.

use std::io::{BufRead, BufReader};
use std::sync::OnceLock;

use flate2::read::GzDecoder;

use crate::dictionary::error::Error;
use crate::dictionary::import::{Named, unpacked};

/// The snapshot `scripts/fetch-cedict.sh` took, as MDBG publishes it.
static SNAPSHOT: &[u8] = include_bytes!("../../assets/cedict/cedict_ts.u8.gz");

/// The built-in CC-CEDICT, un-gzipped.
///
/// # Errors
///
/// The snapshot built in is not gzip, which the script checks before it
/// keeps one.
pub fn built_in_cedict() -> Result<Vec<u8>, Error> {
    unpacked(Named {
        name: "cedict_ts.u8.gz",
        bytes: SNAPSHOT,
    })
}

/// The day MDBG published the built-in CC-CEDICT, `2026-12-11`, from its
/// header's `#! date=`: only the header is un-gzipped.
#[must_use]
pub fn built_in_cedict_date() -> Option<String> {
    static DATE: OnceLock<Option<String>> = OnceLock::new();
    DATE.get_or_init(read_date).clone()
}

fn read_date() -> Option<String> {
    BufReader::new(GzDecoder::new(SNAPSHOT))
        .lines()
        .map_while(Result::ok)
        .take_while(|line| line.starts_with('#'))
        .find_map(|line| {
            let stamp = line.strip_prefix("#! date=")?;
            stamp.split('T').next().map(str::to_owned)
        })
}

#[cfg(test)]
mod tests {
    use super::built_in_cedict_date;

    #[test]
    fn the_snapshot_is_dated_by_its_header() {
        let date = built_in_cedict_date().expect("a date in the header");
        let shape: String = (date.chars())
            .map(|char| if char.is_ascii_digit() { '9' } else { char })
            .collect();
        assert_eq!(shape, "9999-99-99", "{date}");
    }
}

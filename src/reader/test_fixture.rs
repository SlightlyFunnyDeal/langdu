//! The small dictionary every module's tests are built from.
//!
//! It is Traditional-first and deliberately awkward: two readings of one
//! headword, a `u:` syllable, headwords the scripts agree on and headwords
//! they do not, a comment, and a line with no format at all.

use crate::dictionary::{CEDICT, Dictionary};

use crate::reader::lookup::Reader;

pub const CEDICT_SMALL: &[u8] = include_bytes!("../../tests/fixtures/cedict-small.u8");

pub fn dictionary() -> Dictionary {
    Dictionary::from_cedict(CEDICT_SMALL, CEDICT).expect("the fixture parses")
}

pub fn reader() -> Reader {
    Reader::load(CEDICT_SMALL).expect("the fixture parses")
}

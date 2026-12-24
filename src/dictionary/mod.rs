//! Dictionaries in the formats Chinese dictionaries circulate in, each
//! compiled into one form the reader looks words up in.
//!
//! A [`Dictionary`] holds every entry's text in a single buffer and indexes
//! its headwords [folded](fold()) into one script, so a Traditional text finds
//! a Simplified headword and the reverse. It is written once, by an importer,
//! and kept as [`Dictionary::compiled`] bytes from then on.
//!
//! The module touches no platform: files arrive as bytes, and CC-CEDICT is
//! built in, MDBG's under CC BY-SA 4.0.
//!
//! The fold table is derived from `OpenCC`'s character table, used under the
//! Apache License 2.0, and Unicode's Unihan database, used under the Unicode
//! License v3.

mod archive;
mod built_in;
mod cedict;
mod compiled;
mod delimited;
mod dsl;
mod entry;
mod error;
mod fold;
mod html;
mod import;
mod index;
mod mdx;
pub mod moe;
mod stardict;

pub use built_in::{built_in_cedict, built_in_cedict_date};
pub use cedict::CEDICT;
pub use compiled::Summary;
pub use delimited::Layout;
#[cfg(test)]
pub use entry::Body;
pub use entry::{EntryRef, RunKind};
#[cfg(test)]
pub use error::Error;
pub use fold::fold;
pub use import::{Imported, Named, is_dictionary_file};
#[cfg(test)]
pub use index::Builder;
pub use index::Dictionary;
#[cfg(test)]
pub(crate) use moe::concised_workbook;
pub use stardict::is_companion;

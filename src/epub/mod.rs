//! An EPUB and the reader's book model, in both directions.
//!
//! [`read_book`] gives it an EPUB's bytes and gets back the
//! [`Book`](crate::reader::Book) - the chapters in reading order, each
//! flattened to one string with its blocks beside it, the table of contents
//! resolved to positions in those strings, and the pictures the chapters
//! name. [`write_book`] is the way back: the book as an EPUB 3, with a
//! media overlay pairing each sentence the caller answers for with the
//! clip that reads it and a file per chapter holding the English of the
//! sentences it was given any for. [`Opened`] is the way back in for
//! everything else a file holds - its narration and its English - so a
//! book carrying its own answers need never be spoken or translated twice.
//! It is one parse of the container however many of those a caller wants,
//! and the narration may be stopped partway.
//!
//! The module finds nothing for itself. An archive arrives as something the
//! caller opened and leaves through a writer the caller opened; a clip
//! arrives as bytes, or as a path the caller located and this hands to the
//! container to stream as it writes, so a book of audio is never resident
//! at once. Choosing any of those files is the frontends' work.

mod archive;
mod author;
mod blocks;
mod container;
mod error;
mod export;
mod flatten;
mod narration;
mod overlay;
mod plan;
mod resolve;
mod sidecar;
mod tags;
#[cfg(test)]
mod test_epub;
#[cfg(test)]
pub use self::test_epub::TestBook;
#[cfg(test)]
mod tests;
mod translation;

pub use archive::Opened;
pub use container::read_book;
pub use export::{Answers, AudioSource, Credits, Narration, Narrator, Written, write_book};
pub use narration::{Imported, Wanted};

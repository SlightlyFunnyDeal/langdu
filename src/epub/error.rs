//! What reading a book reports to its caller.

use std::fmt;

/// A failure reading an EPUB.
///
/// The container's own error is kept as its message rather than as a source,
/// so that a caller is not tied to the version of the crate this reads with.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The bytes are not an EPUB this module can open.
    Container(String),
    /// The reading order names a document the archive does not hold.
    Missing(String),
    /// The book opened, but its reading order yields no chapter, which
    /// means a file with nothing to read rather than a ragged one.
    Empty,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Container(reason) => write!(formatter, "opening the book: {reason}"),
            Self::Missing(href) => write!(formatter, "the book is missing {href}"),
            Self::Empty => write!(formatter, "the book holds nothing to read"),
        }
    }
}

impl std::error::Error for Error {}

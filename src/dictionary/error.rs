//! What reading a dictionary reports to its caller.

use std::fmt;

/// A dictionary that could not be read, imported, or loaded.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The text is not in the encoding the file declares, at this byte.
    Encoding {
        /// The file, as it was named to the importer.
        file: String,
        /// How far in the text stopped decoding.
        at: usize,
    },
    /// The file parsed, but held no entry, which means the wrong file rather
    /// than a ragged one.
    Empty(String),
    /// The file is in a format, or a variant of one, this module cannot read.
    Unsupported(String),
    /// The file is in a format this module reads, but is damaged.
    Unreadable(String),
    /// A compiled dictionary that does not describe itself, or was written
    /// by another version of this module.
    Compiled(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encoding { file, at } => write!(
                formatter,
                "reading the dictionary: {file} is not in its declared encoding at byte {at}"
            ),
            Self::Empty(reason)
            | Self::Unsupported(reason)
            | Self::Unreadable(reason)
            | Self::Compiled(reason) => write!(formatter, "reading the dictionary: {reason}"),
        }
    }
}

impl std::error::Error for Error {}

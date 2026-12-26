//! What an export of the words is written as: the text file where the reader
//! named, and a folder of clips beside it.

use std::io;
use std::path::PathBuf;

use crate::client::files;
use crate::common::saved::Words;

/// An export under way.
pub(super) struct Bundle {
    /// Where the text file goes.
    to: PathBuf,
    /// The folder of clips.
    media: PathBuf,
}

impl Bundle {
    pub(super) const fn new(to: PathBuf, media: PathBuf) -> Self {
        Self { to, media }
    }

    /// Writes `clip` into the folder as `name`.
    ///
    /// # Errors
    ///
    /// The folder cannot be made, or the clip written.
    pub(super) fn add(&mut self, name: &str, clip: &[u8]) -> io::Result<()> {
        files::save_out(&self.media.join(name), clip)
    }

    /// Writes `notes`, which Anki reads, answering where they are.
    ///
    /// # Errors
    ///
    /// Their folder cannot be made, or the file written.
    pub(super) fn finish(self, notes: &str, _: &Words) -> io::Result<PathBuf> {
        files::save_out(&self.to, notes.as_bytes())?;
        Ok(self.to)
    }
}

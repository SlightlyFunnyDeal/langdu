//! What an export of the words is in a page of a browser: one archive to
//! download, laid out as the installed reader writes its files, with the list
//! itself beside them.

use std::io;
use std::path::{Path, PathBuf};

use crate::client::files;
use crate::client::words::archive::Archive;
use crate::common::saved::Words;

/// An export under way.
pub(super) struct Bundle {
    to: PathBuf,
    media: PathBuf,
    archive: Archive,
}

impl Bundle {
    pub(super) fn new(to: PathBuf, media: PathBuf) -> Self {
        Self {
            to,
            media,
            archive: Archive::default(),
        }
    }

    /// Adds `clip` to the folder as `name`.
    ///
    /// # Errors
    ///
    /// The archive takes no more.
    pub(super) fn add(&mut self, name: &str, clip: &[u8]) -> io::Result<()> {
        let folder = Path::new(self.media.file_name().unwrap_or_default());
        (self.archive).add(&folder.join(name).to_string_lossy(), clip)
    }

    /// Adds `notes`, which Anki reads, and the list of `words`, and downloads
    /// the archive, answering what it is called.
    ///
    /// # Errors
    ///
    /// The archive takes no more.
    pub(super) fn finish(mut self, notes: &str, words: &Words) -> io::Result<PathBuf> {
        let name = files::called(&self.to).to_string();
        self.archive.add(&name, notes.as_bytes())?;
        let to = self.to.with_extension("zip");
        files::save_out(&to, &self.archive.finish(words)?)?;
        Ok(to)
    }
}

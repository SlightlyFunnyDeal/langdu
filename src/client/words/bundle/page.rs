//! What an export of the words is in a page of a browser: one archive to
//! download, laid out as the installed reader writes its files, with the list
//! itself beside them.

use std::borrow::Cow;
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
    /// Starts one called as `to` is, its clips in the folder `media`.
    ///
    /// # Errors
    ///
    /// None here.
    #[cfg_attr(
        test,
        expect(clippy::unnecessary_wraps, reason = "a disk may refuse it")
    )]
    pub(super) fn start(to: PathBuf, media: PathBuf, _: bool) -> io::Result<Self> {
        Ok(Self {
            to,
            media,
            archive: Archive::default(),
        })
    }

    /// Adds `clip` to the folder as `name`.
    ///
    /// # Errors
    ///
    /// The archive takes no more.
    pub(super) fn add(&mut self, name: &str, clip: &[u8]) -> io::Result<()> {
        let folder = named(&self.media);
        self.archive.add(&format!("{folder}/{name}"), clip)
    }

    /// Adds `notes`, which Anki reads, and the list of `words`, and downloads
    /// the archive, answering what it is called.
    ///
    /// # Errors
    ///
    /// The archive takes no more.
    pub(super) fn finish(mut self, notes: &str, words: &Words) -> io::Result<PathBuf> {
        self.archive.add(&named(&self.to), notes.as_bytes())?;
        let to = self.to.with_extension("zip");
        files::save_out(&to, &self.archive.finish(words)?)?;
        Ok(to)
    }
}

/// What `at` is called, without the folder it is in.
fn named(at: &Path) -> Cow<'_, str> {
    at.file_name().unwrap_or_default().to_string_lossy()
}

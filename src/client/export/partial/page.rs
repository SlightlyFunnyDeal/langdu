//! The archive an export writes, in a page of a browser: held in memory until
//! it is finished, and then downloaded.

use std::io::{self, Write};
use std::path::Path;

use crate::client::files;

/// An archive not yet finished.
// shortcut: a whole book spoken aloud is held twice over as it is downloaded; give the browser each part as it comes, should a tablet run out.
pub(super) struct Partial(Vec<u8>);

impl Partial {
    /// Starts an archive.
    ///
    /// # Errors
    ///
    /// None here.
    pub(super) const fn start(_: &Path) -> io::Result<Self> {
        Ok(Self(Vec::new()))
    }

    /// Downloads the archive, called as `to` is.
    ///
    /// # Errors
    ///
    /// None here.
    pub(super) fn finish(self, to: &Path) -> io::Result<()> {
        files::save_out(to, &self.0)
    }

    /// Lets go of what was written.
    pub(super) fn abandon(self) {}
}

impl Write for Partial {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

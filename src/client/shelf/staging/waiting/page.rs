//! Where a compiled dictionary waits until it is kept, in a page of a browser:
//! in memory.

use std::io;
use std::path::Path;

use crate::client::files;

/// Its bytes.
#[derive(Debug)]
pub struct Waiting(Vec<u8>);

impl Waiting {
    /// Holds `compiled`.
    ///
    /// # Errors
    ///
    /// None here.
    #[cfg_attr(
        test,
        expect(clippy::unnecessary_wraps, reason = "a disk may refuse it")
    )]
    pub fn start(compiled: Vec<u8>, _: &Path) -> Result<Self, String> {
        Ok(Self(compiled))
    }

    /// Whether it and the file at `kept` hold the same bytes.
    pub fn is_same_as(&self, kept: &Path) -> bool {
        files::read(kept).is_ok_and(|kept| kept == self.0)
    }

    /// Keeps it as the file at `at`, in place of any there.
    ///
    /// # Errors
    ///
    /// It cannot be written there.
    pub fn keep_as(self, at: &Path) -> io::Result<()> {
        files::write_whole(at, &self.0)
    }
}

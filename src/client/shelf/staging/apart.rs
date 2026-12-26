//! A dictionary compiled off the frame, by the thread that asks for it.

use std::future::{Ready, ready};
use std::path::{Path, PathBuf};

use super::{Staged, stage};

/// Stages the dictionary the files at `picked` hold, as [`stage`] does: this
/// thread is blocked until it is compiled.
///
/// # Errors
///
/// As [`stage`].
pub fn stage_picked(
    picked: &[PathBuf],
    name: Option<&str>,
    dir: &Path,
) -> Ready<Result<Staged, String>> {
    ready(stage(picked, name, dir))
}

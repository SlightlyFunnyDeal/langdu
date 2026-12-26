//! Where a compiled dictionary waits until it is kept: a file beside the kept
//! ones, under a name no row lists.

use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rust_i18n::t;

use crate::client::files::{create_locked, remove_if_dead};
use crate::client::shelf::COMPILED;

/// What a staged dictionary's file is called, with the process staging it and
/// its number there: an import and a fetch may each be staging one, and the
/// name is one no kept file has.
const STAGING: &str = ".importing-";

/// How many this process has staged, which numbers the next one's file.
static STAGED: AtomicU64 = AtomicU64::new(0);

/// The file, which goes with this unless it is kept. It is locked for as long
/// as this is held, so that the next one staged can tell it from one left
/// behind.
#[derive(Debug)]
pub struct Waiting {
    path: PathBuf,
    /// The file at `path`, which no other handle can be sure of reading.
    file: File,
}

impl Waiting {
    /// Writes `compiled` into `dir`, removing what an interrupted one left
    /// there.
    ///
    /// # Errors
    ///
    /// It cannot be written.
    pub(super) fn start(compiled: Vec<u8>, dir: &Path) -> Result<Self, String> {
        let staging = STAGED.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = dir.join(format!("{STAGING}{process}-{staging}.{COMPILED}"));
        let unwritable = |error: io::Error| {
            t!("dict.unwritable", path = path.display(), error = error).into_owned()
        };
        std::fs::create_dir_all(dir).map_err(unwritable)?;
        remove_left_behind(dir);
        let file = create_locked(&path).map_err(unwritable)?;
        // Made before the write, so that one cut short takes its file with it.
        let mut waiting = Self {
            path: path.clone(),
            file,
        };
        waiting.file.write_all(&compiled).map_err(unwritable)?;
        Ok(waiting)
    }

    /// Whether it and the file at `kept` hold the same bytes.
    pub(in crate::client::shelf) fn is_same_as(&self, kept: &Path) -> bool {
        let lengths = (self.file.metadata(), std::fs::metadata(kept));
        if !matches!(lengths, (Ok(ours), Ok(kept)) if ours.len() == kept.len()) {
            return false;
        }
        let mut ours = Vec::new();
        let mut file = &self.file;
        let read = (file.rewind()).and_then(|()| file.read_to_end(&mut ours));
        read.is_ok() && std::fs::read(kept).is_ok_and(|kept| kept == ours)
    }

    /// Keeps it as the file at `at`, in place of any there.
    ///
    /// # Errors
    ///
    /// It cannot be moved there, and is gone.
    pub(in crate::client::shelf) fn keep_as(self, at: &Path) -> io::Result<()> {
        std::fs::rename(&self.path, at)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        // Nothing is there once it is kept, and no other's is.
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Removes the files in `dir` staged by a process that ended before it kept
/// or let go of them.
fn remove_left_behind(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(STAGING) {
            remove_if_dead(&entry.path());
        }
    }
}

#[cfg(test)]
#[path = "waiting/page.rs"]
mod page;

#[cfg(test)]
mod tests {
    use crate::client::fixtures::temp_dir;

    /// What a dictionary waiting on a disk does, one in a page does too.
    macro_rules! tried {
        ($test:ident, $waiting:path) => {
            #[test]
            fn $test() {
                use $waiting as Waiting;
                let dir = temp_dir(stringify!($test));
                let kept = dir.join("kept.ldict");
                let files = || std::fs::read_dir(&dir).expect("the folder").count();
                std::fs::create_dir_all(&dir).expect("a folder of our own");
                std::fs::write(&kept, "old").expect("written");

                let waiting = Waiting::start(b"new".to_vec(), &dir).expect("it waits");
                assert!(!waiting.is_same_as(&kept));
                waiting.keep_as(&kept).expect("it is kept");
                assert_eq!(std::fs::read(&kept).expect("it reads"), b"new");
                assert_eq!(files(), 1);

                let again = Waiting::start(b"new".to_vec(), &dir).expect("it waits");
                assert!(again.is_same_as(&kept));
                assert!(!again.is_same_as(&dir.join("none.ldict")));
                let taken = dir.join("taken.ldict");
                std::fs::create_dir_all(taken.join("full")).expect("a folder in its place");
                assert!(again.keep_as(&taken).is_err());
                assert_eq!(files(), 2, "one refused left its file");

                drop(Waiting::start(b"new".to_vec(), &dir).expect("it waits"));
                assert_eq!(files(), 2, "one let go of left its file");
                let _ = std::fs::remove_dir_all(&dir);
            }
        };
    }

    tried!(one_on_a_disk_is_kept_or_leaves_nothing, super::Waiting);
    tried!(
        one_in_a_page_is_kept_or_leaves_nothing,
        super::page::Waiting
    );
}

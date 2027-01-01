//! What is kept between sessions, as one file each: a clip as an Ogg Opus
//! stream, a translation as the English itself.
//!
//! A cache entry is another program's to open too, and the file a book
//! carries is the file the cache kept - which is what makes an export a
//! copy rather than an encode.
//!
//! Both kinds share one directory and are told apart by their extension, so
//! what a name promises - sixteen hex digits and nothing else - is what
//! keeps a file the reader put there of its own from being read as either.
//!
//! Every entry is written whole through [`crate::client::files`]. A clip
//! arrives two ways - encoded from a voice that just spoke, and copied out of
//! a book - and what a name promises is the same either way.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;
use web_time::SystemTime;

use crate::client::files::{PARTIAL, exists, modified, write_bytes};
use crate::common::clip::opus;
use crate::common::naming::named;

/// What a finished clip is called.
pub(crate) const CLIP: &str = "opus";

/// What a translation is called.
pub(crate) const TRANSLATION: &str = "txt";

/// How old a `.partial` is before it is taken for one whose writer is gone. A
/// younger one may be another langdu's, still being written.
const ABANDONED: Duration = Duration::from_hours(1);

/// The disk half of a cache: one kind of file, in a directory it may share
/// with another kind.
///
/// Asked by name rather than by sentence, since what goes into a name is the
/// cache's to know, and a clip may be asked for under a voice not in use.
#[derive(Debug, Clone)]
pub(super) struct Store {
    /// Where files are kept between sessions, if they are.
    dir: Option<PathBuf>,
    /// What that directory held when it was last read, and what was written
    /// here since. Asking the filesystem instead would be a syscall on every
    /// frame of every sentence.
    stored: HashSet<u64>,
    extension: &'static str,
}

impl Store {
    /// The files under `dir` called `extension`, or none and nowhere to put
    /// one without a directory.
    pub(super) fn open(dir: Option<PathBuf>, extension: &'static str) -> Self {
        let mut store = Self {
            dir,
            stored: HashSet::new(),
            extension,
        };
        store.catch_up();
        store
    }

    /// Reads the directory again, for what another langdu has written and
    /// cleared since.
    pub(super) fn catch_up(&mut self) {
        if let Some(dir) = self.dir.as_deref() {
            self.stored = stored_in(dir, self.extension);
        }
    }

    /// Whether a file is there under `name` that this does not hold, as one
    /// another langdu wrote since is. Asks the filesystem.
    pub(super) fn has_missed(&self, name: u64) -> bool {
        !self.holds(name) && self.file(name).is_some_and(|at| exists(&at))
    }

    /// Whether a file is kept under `name`.
    pub(super) fn holds(&self, name: u64) -> bool {
        self.stored.contains(&name)
    }

    /// Where `name` would be kept, whether or not it is; `None` without a
    /// directory.
    pub(super) fn file(&self, name: u64) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join(self.file_name(name)))
    }

    /// What the file under `name` is called.
    pub(super) fn file_name(&self, name: u64) -> String {
        format!("{}.{}", named(name), self.extension)
    }

    /// Where `name` is kept, if it is.
    pub(super) fn held_file(&self, name: u64) -> Option<PathBuf> {
        if self.holds(name) {
            self.file(name)
        } else {
            None
        }
    }

    /// Keeps `bytes` under `name`, which is held only if they were written.
    pub(super) fn write(&mut self, name: u64, bytes: &[u8]) {
        if self.file(name).is_some_and(|at| write_bytes(&at, bytes)) {
            self.claim(name);
        }
    }

    /// Takes the word of whoever wrote it that a file is there under `name`.
    pub(super) fn claim(&mut self, name: u64) {
        self.stored.insert(name);
    }

    /// Forgets `name` and deletes its file, which may be one another langdu
    /// wrote since the directory was read.
    pub(super) fn remove(&mut self, name: u64) {
        self.stored.remove(&name);
        if let Some(at) = self.file(name) {
            let _ = std::fs::remove_file(at);
        }
    }

    /// Forgets every name and deletes every file of this kind, those written
    /// since the directory was read included. Any other file is left.
    pub(super) fn clear(&mut self) {
        self.stored.clear();
        let Some(dir) = self.dir.as_deref() else {
            return;
        };
        let suffix = format!(".{}", self.extension);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if named_by(&entry, &suffix).is_some() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// What a thread fills this store through, passing over what is stored
    /// and the names in `also`.
    pub(super) fn deposits(&self, also: impl IntoIterator<Item = u64>) -> Deposits {
        let mut filled = self.clone();
        filled.stored.extend(also);
        Deposits(filled)
    }
}

/// The half of a [`Store`] a thread owns while it fills it.
///
/// Carries its own copy of the names, since the store goes on being read
/// elsewhere; what lands goes back through [`Store::claim`].
#[derive(Debug)]
pub(super) struct Deposits(Store);

impl Deposits {
    /// Whether nothing answers for `name` yet.
    pub(super) fn wants(&self, name: u64) -> bool {
        !self.0.holds(name)
    }

    /// Takes `bytes` as what `name` answers with, saying whether they were
    /// written; `None` where something answered already.
    ///
    /// A write that fails leaves the name wanted. Having nowhere to write
    /// does not, the name being answered for in memory.
    pub(super) fn deposit(&mut self, name: u64, bytes: &[u8]) -> Option<bool> {
        if !self.wants(name) {
            return None;
        }
        if self.0.dir.is_none() {
            self.0.claim(name);
            return Some(false);
        }
        self.0.write(name, bytes);
        Some(self.0.holds(name))
    }
}

/// What a directory already holds of one kind, by the names it holds them
/// under.
///
/// Sweeps what an interrupted write left behind as it goes, on the walk it
/// was making anyway: an import copying a book's worth of clips is long
/// enough to be killed part way through one.
fn stored_in(dir: &Path, extension: &str) -> HashSet<u64> {
    let suffix = format!(".{extension}");
    let mut stored = HashSet::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|kind| kind == PARTIAL) {
            if is_abandoned(&path) {
                let _ = std::fs::remove_file(path);
            }
        } else if let Some(name) = named_by(&entry, &suffix) {
            stored.insert(name);
        }
    }
    stored
}

/// Whether the `.partial` at `at` was left by a write that was cut short. One
/// that does not say when it was written, or says a time to come, was not.
fn is_abandoned(at: &Path) -> bool {
    modified(at)
        .and_then(|written| SystemTime::now().duration_since(written).ok())
        .is_some_and(|age| age > ABANDONED)
}

/// The name a file is kept under, if it is one of ours of this kind.
fn named_by(entry: &std::fs::DirEntry, suffix: &str) -> Option<u64> {
    let file = entry.file_name();
    let named = file.to_str()?.strip_suffix(suffix)?;
    u64::from_str_radix(named, 16).ok()
}

/// How long the clip at `at` sounds for, read from its two ends alone.
///
/// The export asks this of every clip it carries, so what it must not do
/// is decode one: a stream says where it begins in its first page and
/// where it ends in its last, and a book of clips is gigabytes between.
pub(super) fn duration_of(at: &Path) -> Option<Duration> {
    let mut file = File::open(at).ok()?;
    let length = file.metadata().ok()?.len();
    let reach = opus::PAGE.min(length);
    let head = read_at(&mut file, 0, reach)?;
    // A clip is smaller than a page reaches, so its two ends are almost
    // always one read - and an export asks this once a sentence.
    if length <= opus::PAGE {
        return opus::duration_of(&head, &head);
    }
    let tail = read_at(&mut file, length - reach, reach)?;
    opus::duration_of(&head, &tail)
}

/// Part of a file, for something that wants its ends rather than its
/// middle.
fn read_at(file: &mut File, from: u64, length: u64) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = vec![0; usize::try_from(length).ok()?];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{CLIP, Store, TRANSLATION};
    use crate::client::fixtures::temp_dir;

    /// The two kinds share a directory and even a name, so all that keeps a
    /// clear of one off the other is the extension.
    #[test]
    fn two_kinds_in_one_directory_leave_each_other_alone() {
        let dir = temp_dir("store-kinds");
        let mut clips = Store::open(Some(dir.clone()), CLIP);
        let mut english = Store::open(Some(dir.clone()), TRANSLATION);
        clips.write(1, b"a clip");
        english.write(1, b"some English");

        clips.clear();

        assert!(clips.held_file(1).is_none(), "the clip is still held");
        assert!(!clips.file(1).expect("a directory").exists());
        let kept = english.held_file(1).expect("the English is still held");
        assert_eq!(std::fs::read(kept).expect("its file"), b"some English");
        let after = Store::open(Some(dir.clone()), TRANSLATION);
        assert!(after.holds(1), "a later session does not find it");
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// A sentence a book repeats lands once with nowhere to write it; one the
    /// disk refused is not taken at all, so a later copy may still land.
    #[test]
    fn a_name_is_given_up_only_where_its_write_failed() {
        let mut nowhere = Store::open(None, CLIP).deposits([]);
        assert_eq!(nowhere.deposit(1, b"a clip"), Some(false));
        assert_eq!(nowhere.deposit(1, b"a clip"), None, "it landed twice");

        let at = temp_dir("store-refusing");
        std::fs::write(&at, b"a file, not a directory").expect("a file");
        let mut refused = Store::open(Some(at.join("clips")), CLIP).deposits([2]);
        assert_eq!(refused.deposit(1, b"a clip"), Some(false));
        assert!(refused.wants(1), "it is claimed with no file behind it");
        assert_eq!(refused.deposit(2, b"a clip"), None, "one held already");
        let _ = std::fs::remove_file(&at);
    }
}

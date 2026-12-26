//! What a page of a browser holds of a reader's files: every one it keeps,
//! in memory, and the one book that is open.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use web_time::SystemTime;

/// A file: its bytes, and when they were written.
#[derive(Debug, Clone)]
struct Kept {
    bytes: Arc<[u8]>,
    modified: SystemTime,
}

/// The files, by their whole paths.
#[derive(Debug, Default)]
pub(super) struct Shelf {
    kept: BTreeMap<PathBuf, Kept>,
    /// The book that is open, which may be tens of megabytes, so the one
    /// before it is let go of.
    book: Option<(PathBuf, Arc<[u8]>)>,
}

impl Shelf {
    /// A shelf with nothing on it.
    pub(super) const fn new() -> Self {
        Self {
            kept: BTreeMap::new(),
            book: None,
        }
    }

    /// The bytes at `at`, a file kept or the book that is open.
    ///
    /// # Errors
    ///
    /// Neither is there: [`io::ErrorKind::NotFound`].
    pub(super) fn read(&self, at: &Path) -> io::Result<Arc<[u8]>> {
        let book = (self.book.iter()).find(|(path, _)| path == at);
        (self.kept.get(at).map(|kept| &kept.bytes))
            .or(book.map(|(_, bytes)| bytes))
            .map(Arc::clone)
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    /// When the file at `at` was written, if it is kept.
    pub(super) fn modified(&self, at: &Path) -> Option<SystemTime> {
        self.kept.get(at).map(|kept| kept.modified)
    }

    /// The files kept right under `dir`.
    pub(super) fn list(&self, dir: &Path) -> Vec<PathBuf> {
        let is_in = |path: &&PathBuf| path.parent() == Some(dir);
        self.kept.keys().filter(is_in).cloned().collect()
    }

    /// Keeps `bytes` at `at`, written at `modified`.
    pub(super) fn write(&mut self, at: &Path, bytes: Vec<u8>, modified: SystemTime) {
        let bytes = bytes.into();
        self.kept.insert(at.to_owned(), Kept { bytes, modified });
    }

    /// Takes the file at `at` away, answering whether it was kept.
    pub(super) fn remove(&mut self, at: &Path) -> bool {
        self.kept.remove(at).is_some()
    }

    /// Holds the book at `at` as the one open, in place of the last.
    pub(super) fn hold(&mut self, at: PathBuf, bytes: Vec<u8>) {
        self.book = Some((at, bytes.into()));
    }

    /// The book held, and where.
    pub(super) fn held(&self) -> Option<&(PathBuf, Arc<[u8]>)> {
        self.book.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use web_time::SystemTime;

    use super::Shelf;

    fn read(shelf: &Shelf, at: &str) -> Result<Vec<u8>, ErrorKind> {
        (shelf.read(Path::new(at)))
            .map(|bytes| bytes.to_vec())
            .map_err(|why| why.kind())
    }

    /// What was written last is what is read, with the time it came with,
    /// until it is taken away.
    #[test]
    fn a_file_is_what_was_last_written_there() {
        let mut shelf = Shelf::new();
        let at = Path::new(".config/langdu/config.toml");
        let later = SystemTime::UNIX_EPOCH + Duration::from_secs(7);
        shelf.write(at, b"one".to_vec(), SystemTime::UNIX_EPOCH);
        shelf.write(at, b"two".to_vec(), later);

        assert_eq!(
            read(&shelf, ".config/langdu/config.toml"),
            Ok(b"two".to_vec())
        );
        assert_eq!(shelf.modified(at), Some(later));
        assert!(shelf.remove(at));
        assert!(!shelf.remove(at), "it is gone");
        assert_eq!(
            read(&shelf, ".config/langdu/config.toml"),
            Err(ErrorKind::NotFound)
        );
    }

    /// A folder lists what is in it and not in one under it, as a disk's
    /// does, and never the book that is open.
    #[test]
    fn a_folder_lists_only_its_own_files() {
        let mut shelf = Shelf::new();
        for at in ["a/one", "a/two", "a/b/three", "four"] {
            shelf.write(Path::new(at), Vec::new(), SystemTime::UNIX_EPOCH);
        }
        shelf.hold(PathBuf::from("a/book"), Vec::new());

        let listed = shelf.list(Path::new("a"));

        assert_eq!(listed, [Path::new("a/one"), Path::new("a/two")]);
    }

    /// The book open is read as a file is, and only until the next.
    #[test]
    fn one_book_is_held_at_a_time() {
        let mut shelf = Shelf::new();
        shelf.hold(PathBuf::from("books/1/a.epub"), b"a".to_vec());
        assert_eq!(read(&shelf, "books/1/a.epub"), Ok(b"a".to_vec()));

        shelf.hold(PathBuf::from("books/2/b.epub"), b"b".to_vec());

        assert_eq!(read(&shelf, "books/2/b.epub"), Ok(b"b".to_vec()));
        let held = shelf.held().map(|(at, _)| at.as_path());
        assert_eq!(held, Some(Path::new("books/2/b.epub")));
        assert_eq!(read(&shelf, "books/1/a.epub"), Err(ErrorKind::NotFound));
    }
}

//! An export as the one file a browser downloads: what Anki imports, and the
//! list itself, which a page takes back when the file is opened there. It puts
//! back what a browser has cleared, and carries the words to another.

use std::collections::HashSet;
use std::io::{self, Cursor, Read, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::WORDS_FILE;
use crate::client::open::ZIP_MAGIC;
use crate::common::saved::Words;

/// An archive being made, in memory.
pub(super) struct Archive {
    into: ZipWriter<Cursor<Vec<u8>>>,
    names: HashSet<String>,
}

impl Default for Archive {
    fn default() -> Self {
        Self {
            into: ZipWriter::new(Cursor::default()),
            names: HashSet::new(),
        }
    }
}

impl Archive {
    /// Adds `bytes` as the file called `name`, its folders in it, unless it is
    /// there: two words of one sentence share its clip.
    ///
    /// # Errors
    ///
    /// The archive takes no more.
    pub(super) fn add(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        if self.names.insert(name.to_owned()) {
            // Audio, which is nearly all of it, does not deflate.
            let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            self.into.start_file(name, stored)?;
            self.into.write_all(bytes)?;
        }
        Ok(())
    }

    /// The archive, `words` added as the list [`list_in`] finds.
    ///
    /// # Errors
    ///
    /// The archive takes no more.
    pub(super) fn finish(mut self, words: &Words) -> io::Result<Vec<u8>> {
        self.add(WORDS_FILE, words.rendered().as_bytes())?;
        Ok(self.into.finish()?.into_inner())
    }
}

/// The words in `bytes`, a file called `name`, if that is an export or a list:
/// a book is neither.
pub(crate) fn list_in(name: &Path, bytes: &[u8]) -> Option<Words> {
    let mut text = String::new();
    if bytes.starts_with(ZIP_MAGIC) {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
        let mut list = archive.by_name(WORDS_FILE).ok()?;
        list.read_to_string(&mut text).ok()?;
    } else if name.extension() == Path::new(WORDS_FILE).extension() {
        text.push_str(std::str::from_utf8(bytes).ok()?);
    }
    let words = Words::parsed(&text);
    (!words.saved().is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Archive, list_in};
    use crate::client::words::tests::one_word;

    /// The archive holds every file under its own name, and gives back the
    /// list, whatever it was renamed.
    #[test]
    fn an_archive_gives_back_its_files_and_the_list() {
        let mut archive = Archive::default();
        archive.add("a.tsv", b"notes").expect("it takes it");
        for _ in 0..2 {
            let clip = archive.add("a-media/b.opus", b"clip");
            clip.expect("it takes one twice");
        }
        let bytes = archive.finish(&one_word()).expect("it is whole");

        let mut read = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).expect("a zip");
        assert_eq!(read.len(), 3);
        for (name, held) in [("a.tsv", "notes"), ("a-media/b.opus", "clip")] {
            let file = read.by_name(name).expect("its name");
            assert_eq!(std::io::read_to_string(file).expect("it reads"), held);
        }
        assert_eq!(
            list_in(Path::new("words (1).zip"), &bytes),
            Some(one_word())
        );
    }

    /// A list alone is taken by its ending, and nothing else is taken for
    /// one: not a book, another archive, a text, nor a list of nothing.
    #[test]
    fn only_a_list_is_taken_for_one() {
        let list = one_word().rendered();
        assert_eq!(
            list_in(Path::new("words.tsv"), list.as_bytes()),
            Some(one_word())
        );

        let mut other = Archive::default();
        other
            .add("notes.txt", list.as_bytes())
            .expect("it takes it");
        let other = other.into.finish().expect("it is whole").into_inner();
        for (name, bytes) in [
            ("words.txt", list.as_bytes()),
            ("words.tsv", b"front\tback\n"),
            ("words.tsv", b""),
            ("words.zip", b"PK\x03\x04"),
            ("words.zip", &other),
        ] {
            assert_eq!(list_in(Path::new(name), bytes), None, "{name}");
        }
    }
}

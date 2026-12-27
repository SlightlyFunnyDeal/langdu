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
    /// Starts one to `to`, making the folder `media` where it `has_clips`.
    ///
    /// # Errors
    ///
    /// The folder cannot be made.
    pub(super) fn start(to: PathBuf, media: PathBuf, has_clips: bool) -> io::Result<Self> {
        if has_clips {
            std::fs::create_dir_all(&media)?;
        }
        Ok(Self { to, media })
    }

    /// Writes `clip` into the folder as `name`.
    ///
    /// # Errors
    ///
    /// It cannot be written.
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

#[cfg(test)]
#[path = "bundle/page.rs"]
mod page;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Bundle, page};
    use crate::client::fixtures::temp_dir;
    use crate::client::words::archive::list_in;
    use crate::client::words::tests::one_word;

    const NOTES: &str = "一起\t[sound:a.opus]";

    /// What a page downloads holds the files the installed reader writes,
    /// under the names and in the folder they have there, and the list.
    #[test]
    fn a_page_downloads_what_is_written_elsewhere() {
        let dir = temp_dir("words-bundles");
        let (to, media) = (dir.join("w.tsv"), dir.join("w-media"));
        let mut written = Bundle::start(to.clone(), media.clone(), true).expect("a folder");
        written.add("a.opus", b"clip").expect("it is written");
        let at = written.finish(NOTES, &one_word()).expect("it is written");
        assert_eq!(at, to);
        let mut held = page::Bundle::start(to, media, true).expect("an archive");
        held.add("a.opus", b"clip").expect("it takes it");

        let zip = held.finish(NOTES, &one_word()).expect("it is downloaded");

        assert_eq!(zip, dir.join("w.zip"));
        let zip = std::fs::read(zip).expect("it reads");
        let mut read = zip::ZipArchive::new(std::io::Cursor::new(&zip)).expect("a zip");
        assert_eq!(read.len(), 3);
        for name in ["w.tsv", "w-media/a.opus"] {
            let file = read.by_name(name).expect("its name");
            let there = std::fs::read_to_string(dir.join(name)).expect("it reads");
            assert_eq!(std::io::read_to_string(file).expect("it reads"), there);
        }
        assert_eq!(list_in(Path::new("w.zip"), &zip), Some(one_word()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

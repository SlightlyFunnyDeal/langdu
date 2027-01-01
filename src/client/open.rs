//! Opening what the command line names: the dictionary, and a book, page
//! or text, both read before a frontend starts.

use std::io::{Read, Seek};
use std::path::Path;

use crate::reader::Book;
use rust_i18n::t;

use crate::client::article::{self, Web};
use crate::client::background::wait;
use crate::client::files;
use crate::client::kept::Kept;

/// The page the command line names, if what it names is a page.
#[must_use]
pub fn page_named(book: &Path) -> Option<&str> {
    book.to_str().filter(|named| article::is_url(named))
}

/// The file the command line names, which is what an export is written
/// beside - unless it names a page, which has no directory to be beside, or
/// a copy kept under `kept`, which is no file of the reader's.
#[must_use]
pub fn source_of<'a>(book: &'a Path, kept: Option<&Kept>) -> Option<&'a Path> {
    let is_kept = kept.is_some_and(|kept| kept.holds(book));
    (page_named(book).is_none() && !is_kept).then_some(book)
}

/// What a zip archive, and so an EPUB, opens with.
pub(super) const ZIP_MAGIC: &[u8] = b"PK\x03\x04";

/// A book, and whether the file it came from is one that may carry audio.
pub struct Loaded {
    /// The book itself.
    pub book: Book,
    /// Only an EPUB carries narration, so only an EPUB is worth opening a
    /// second time to look for it.
    pub is_epub: bool,
}

/// Reads a book before a frontend starts, for the reason the dictionary
/// is: a file that will not open is a message on the shell.
///
/// A page is the one thing told by its name, there being no file to read:
/// its copy under `kept` where one is kept, else fetched and kept there, with
/// its pictures where `has_pictures`.
///
/// # Errors
///
/// As [`load_file`], or the page cannot be fetched.
pub fn load_book(path: &Path, kept: Option<&Kept>, has_pictures: bool) -> Result<Loaded, String> {
    match page_named(path) {
        Some(url) => Ok(Loaded {
            book: page(url, kept, has_pictures)?,
            is_epub: false,
        }),
        None => load_file(path, kept),
    }
}

/// Reads the book in the file at `path`; a copy under `kept` is read as the
/// book it keeps.
///
/// What it is is read off the bytes rather than off the name, since a book
/// is a book whatever it is called - but off four of them rather than all
/// of them, since an EPUB is read through the file rather than out of it.
///
/// # Errors
///
/// The file cannot be read, or is neither an EPUB nor UTF-8 text.
pub fn load_file(path: &Path, kept: Option<&Kept>) -> Result<Loaded, String> {
    if kept.is_some_and(|kept| kept.holds(path)) {
        return Ok(Loaded {
            book: crate::client::kept::open(path)?,
            is_epub: false,
        });
    }
    let named = files::called(path);
    let unreadable = |error: std::io::Error| {
        t!("open.book-unreadable", path = &named, error = error).into_owned()
    };
    let mut file = files::open(path).map_err(unreadable)?;
    let mut magic = [0; ZIP_MAGIC.len()];
    let is_epub = file.read_exact(&mut magic).is_ok() && magic == ZIP_MAGIC;
    file.rewind().map_err(unreadable)?;

    if is_epub {
        let book = crate::epub::read_book(file)
            .map_err(|error| t!("open.unreadable", path = &named, error = error).into_owned())?;
        return Ok(Loaded {
            book,
            is_epub: true,
        });
    }
    let mut text = String::new();
    file.read_to_string(&mut text)
        .map_err(|_| t!("open.not-a-book", path = &named).into_owned())?;
    Ok(Loaded {
        book: crate::common::text::as_book(
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
            text,
        ),
        is_epub: false,
    })
}

/// The page at `url`: its copy under `kept` where one is kept, else
/// fetched, and kept there, with its pictures where `has_pictures`.
fn page(url: &str, kept: Option<&Kept>, has_pictures: bool) -> Result<Book, String> {
    // A copy that will not read is fetched past, as the reader's own opening
    // of an address does.
    if let Some(book) = kept
        .and_then(|kept| kept.find(url))
        .and_then(|copy| crate::client::kept::open(&copy).ok())
    {
        return Ok(book);
    }
    let source = PageSource {
        web: Web::Network,
        kept: kept.cloned(),
        has_pictures,
    };
    wait(source.fetch(url)).map_err(|error| error.to_string())?
}

/// How a page is fetched.
#[derive(Debug, Clone)]
pub struct PageSource {
    /// What it is fetched through.
    pub web: Web,
    /// Where its copy is kept, where copies are.
    pub kept: Option<Kept>,
    /// Whether its pictures are fetched with it.
    pub has_pictures: bool,
}

impl PageSource {
    /// The page at `url`, fetched and kept.
    ///
    /// # Errors
    ///
    /// What [`Web::page`] refuses with.
    pub async fn fetch(&self, url: &str) -> Result<Book, String> {
        let mut page = self.web.page(url).await?;
        if self.has_pictures {
            page = self.web.pictured(page, url).await;
        }
        if let Some(kept) = &self.kept {
            kept.keep_page(url, &page.html);
        }
        Ok(page.book)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{load_book, load_file};
    use crate::client::article::article;
    use crate::client::kept::Kept;
    use crate::epub::TestBook;

    /// A file the process is the only writer of, so a test needs no
    /// environment and leaves nothing behind.
    fn written(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("langdu-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).expect("a temporary file");
        path
    }

    /// What a file is is read off its bytes rather than off its name, so a
    /// book is a book whatever it is called.
    #[test]
    fn a_plain_text_opens_as_a_book_of_one_chapter() {
        let path = written("plain.epub", "床前明月光\n疑是地上霜".as_bytes());

        let loaded = load_file(&path, None).expect("a book");

        assert!(!loaded.is_epub, "a text named .epub was taken for one");
        assert_eq!(loaded.book.chapters.len(), 1);
        assert_eq!(loaded.book.chapters[0].text, "床前明月光\n疑是地上霜");
        assert_eq!(loaded.book.chapters[0].blocks.len(), 2);
        std::fs::remove_file(path).ok();
    }

    /// An EPUB is told by its first bytes too, and read chapter by chapter
    /// rather than as one text.
    #[test]
    fn an_epub_opens_as_its_chapters() {
        let book = TestBook::new("唐詩")
            .chapter("one.xhtml", "<p>床前明月光</p>")
            .chapter("two.xhtml", "<p>白日依山盡</p>");
        let path = written("book.txt", &book.bytes());

        let loaded = load_file(&path, None).expect("a book");

        assert!(loaded.is_epub, "an EPUB named .txt was read as text");
        let texts: Vec<&str> = loaded
            .book
            .chapters
            .iter()
            .map(|chapter| chapter.text.as_str())
            .collect();
        assert_eq!(texts, ["床前明月光", "白日依山盡"]);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn bytes_that_are_neither_an_epub_nor_text_are_refused() {
        let path = written("bytes.txt", &[0xff, 0xfe, 0x00]);

        assert!(load_file(&path, None).is_err());
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn a_file_that_is_not_there_is_refused() {
        assert!(load_file(Path::new("no/such/book.epub"), None).is_err());
    }

    /// A page kept opens from its copy, so naming it at the start reaches
    /// no network: the address here is one nothing answers.
    #[test]
    fn a_kept_page_opens_from_its_copy() {
        let url = "http://127.0.0.1:9/a";
        let paragraph = "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。</p>";
        let html = format!(
            "<html><head><title>颱風</title></head><body><article>{}</article></body></html>",
            paragraph.repeat(4)
        );
        let page = article(&html, url).expect("an article");
        let kept = Kept::at(crate::client::fixtures::temp_dir("open-kept"));
        kept.keep_page(url, &page.html);

        let loaded = load_book(Path::new(url), Some(&kept), true).expect("the copy");

        assert_eq!(loaded.book.chapters[0].text, page.book.chapters[0].text);
    }
}

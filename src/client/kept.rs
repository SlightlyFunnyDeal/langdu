//! Copies of what a reader opened that is not a file of their own - a web
//! article, a pasted text - so it opens again at once, without a network,
//! as the very book it was: its place and its clips are kept by that.
//!
//! An article is kept as the page [`crate::client::article::read_kept`] reads; a
//! text as its title on the first line and the text after it. A copy of a
//! page is named by the page's address, so the address finds it without an
//! index; a paste by the book it is.

use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use crate::common::naming::{book_name, fingerprint, named};
use crate::common::text::as_book;
use crate::reader::Book;
use rust_i18n::t;

use crate::client::article::{HEAD_END, head_of, read_kept};
use crate::client::files::{self, read_text, write_bytes};
use crate::client::news::one_line;
use crate::client::paths::data_dir;

/// The directory under the data directory articles and pastes are kept in.
const ARTICLES: &str = "articles";

/// What a kept page is written as, and a kept text.
const PAGE: &str = "html";
const TEXT: &str = "txt";

/// The copies kept under one directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    dir: PathBuf,
}

impl Kept {
    /// The copies kept under `dir`.
    #[must_use]
    pub const fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The reader's own, in the data directory.
    #[must_use]
    pub fn in_data() -> Self {
        Self::at(data_dir().join(ARTICLES))
    }

    fn named_for(&self, url: &str, extension: &str) -> PathBuf {
        let name = named(fingerprint(&[url.as_bytes()]));
        self.dir.join(name).with_extension(extension)
    }

    /// Keeps `html`, a copy [`crate::client::article::article`] made, as the page at
    /// `url`, in place of any copy of it there was. A copy that cannot be
    /// written is said in the log; the page reads all the same.
    pub fn keep_page(&self, url: &str, html: &str) {
        let _ = files::remove(&self.named_for(url, TEXT));
        written(&self.named_for(url, PAGE), html);
    }

    /// Keeps `text`, titled `title`, as the page at `url` - one read from
    /// what its feed carried, its page being unreadable.
    pub fn keep_text(&self, url: &str, title: &str, text: &str) {
        let _ = files::remove(&self.named_for(url, PAGE));
        written(&self.named_for(url, TEXT), &titled(title, text));
    }

    /// Keeps `book`, a pasted text, answering where, which is what it is
    /// opened again by.
    #[must_use]
    pub fn keep_paste(&self, book: &Book) -> Option<PathBuf> {
        let path = self.dir.join(named(book_name(book))).with_extension(TEXT);
        let text = book
            .chapters
            .first()
            .map_or("", |chapter| chapter.text.as_str());
        written(&path, &titled(&book.title, text)).then_some(path)
    }

    /// Where the copy of the page at `url` is, if one is kept.
    #[must_use]
    pub fn find(&self, url: &str) -> Option<PathBuf> {
        [PAGE, TEXT]
            .into_iter()
            .map(|extension| self.named_for(url, extension))
            .find(|path| files::exists(path))
    }

    /// Every copy kept here, in no order.
    #[must_use]
    pub fn copies(&self) -> Vec<PathBuf> {
        let mut copies = files::list(&self.dir);
        copies.retain(|path| {
            (path.extension()).is_some_and(|extension| extension == PAGE || extension == TEXT)
        });
        copies
    }

    /// Whether `path` names a copy kept here, rather than a reader's file;
    /// a relative one is read from the working directory.
    #[must_use]
    pub fn holds(&self, path: &Path) -> bool {
        files::absolute(path).parent() == Some(files::absolute(&self.dir).as_path())
    }

    /// Takes the copy at `path` away; a reader's own file is never touched.
    pub fn remove(&self, path: &Path) {
        let is_kept = self.holds(path) || files::keeps_book(path);
        if is_kept && files::remove(path).is_err() {
            tracing::warn!(path = %path.display(), "a kept copy was not removed");
        }
    }
}

/// The book the copy at `path` is.
///
/// # Errors
///
/// The copy cannot be read, or holds nothing to read.
pub fn open(path: &Path) -> Result<Book, String> {
    let text =
        read_text(path).map_err(|_| t!("kept.unreadable", path = path.display()).into_owned())?;
    if is_page(path) {
        return read_kept(&text);
    }
    let (title, body) = text.split_once('\n').unwrap_or((text.as_str(), ""));
    Ok(as_book(title.to_owned(), body.to_owned()))
}

/// What the copy at `path` is called and the address of the page it is, as
/// far as it says either: a copy that does not read says neither.
#[must_use]
pub fn described(path: &Path) -> (String, Option<String>) {
    if is_page(path) {
        return head_of(&head_at(path).unwrap_or_default());
    }
    let text = read_text(path).unwrap_or_default();
    (text.lines().next().unwrap_or_default().to_owned(), None)
}

/// The copy at `path` as far as its head goes: the article after it may carry
/// megabytes of pictures.
fn head_at(path: &Path) -> io::Result<String> {
    let mut copy = BufReader::new(files::open(path)?);
    let mut head = Vec::new();
    while !head.ends_with(HEAD_END.as_bytes()) && copy.read_until(b'>', &mut head)? > 0 {}
    String::from_utf8(head).map_err(io::Error::other)
}

/// Whether the copy at `path` is kept as a page rather than as a text.
fn is_page(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == PAGE)
}

/// A text as a copy keeps it: its title on the first line, the text after.
fn titled(title: &str, text: &str) -> String {
    format!("{}\n{text}", one_line(title))
}

/// Writes `text` at `path`, answering whether it is there; one that is not
/// is said in the log.
fn written(path: &Path, text: &str) -> bool {
    let is_written = write_bytes(path, text.as_bytes());
    if !is_written {
        tracing::warn!(path = %path.display(), "a copy was not kept");
    }
    is_written
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::common::naming::book_name;
    use crate::common::text::as_book;

    use super::{Kept, described, open};
    use crate::client::article::article;
    use crate::client::fixtures::temp_dir;

    const URL: &str = "https://news.example/a?uid=3&pid=7";

    fn page_html() -> String {
        let paragraph = "<p>颱風預計週三晚間登陸臺灣東部，氣象署提醒民眾做好防颱準備。</p>";
        format!(
            "<html lang=\"zh-Hant\"><head><title>颱風來襲</title></head><body><article>{}</article></body></html>",
            paragraph.repeat(4)
        )
    }

    /// A page kept is found by its address and opens as the book it was.
    #[test]
    fn a_kept_page_is_found_by_its_address_and_opens_as_it_was() {
        let kept = Kept::at(temp_dir("kept-page"));
        let page = article(&page_html(), URL).expect("an article");
        assert_eq!(kept.find(URL), None);

        kept.keep_page(URL, &page.html);

        let found = kept.find(URL).expect("found");
        assert!(kept.holds(&found));
        let opened = open(&found).expect("opened");
        assert_eq!(book_name(&opened), book_name(&page.book));
    }

    /// A page read from its feed is kept as text under the same address,
    /// in place of a copy of the page, and opens as the same book.
    #[test]
    fn a_feed_text_is_kept_under_the_pages_address() {
        let kept = Kept::at(temp_dir("kept-feed"));
        let page = article(&page_html(), URL).expect("an article");
        kept.keep_page(URL, &page.html);

        kept.keep_text(URL, "颱風遠離", "颱風已經遠離。\n明天放晴。");

        let found = kept.find(URL).expect("found");
        assert_eq!(found.extension().and_then(|it| it.to_str()), Some("txt"));
        let opened = open(&found).expect("opened");
        let fallback = as_book(
            "颱風遠離".to_owned(),
            "颱風已經遠離。\n明天放晴。".to_owned(),
        );
        assert_eq!(book_name(&opened), book_name(&fallback));
        assert_eq!(opened.title, "颱風遠離");

        kept.keep_page(URL, &page.html);
        let again = kept.find(URL).expect("found");
        assert_eq!(again.extension().and_then(|it| it.to_str()), Some("html"));
        assert!(!found.exists(), "the feed's text stayed beside the page");
    }

    /// A paste is kept where it is opened again from, as the same book.
    #[test]
    fn a_paste_opens_again_as_the_same_book() {
        let kept = Kept::at(temp_dir("kept-paste"));
        let text = "床前明月光\n疑是地上霜";

        let path = kept
            .keep_paste(&as_book("床前明月光".to_owned(), text.to_owned()))
            .expect("kept");

        let opened = open(&path).expect("opened");
        assert_eq!(opened.title, "床前明月光");
        assert_eq!(opened.chapters[0].text, text);
        assert_eq!(
            book_name(&opened),
            book_name(&as_book("床前明月光".to_owned(), text.to_owned()))
        );
    }

    /// Only a copy kept here is taken away; a reader's own file never is.
    #[test]
    fn only_a_kept_copy_is_removed() {
        let dir = temp_dir("kept-remove");
        let kept = Kept::at(dir.join("articles"));
        let path = kept
            .keep_paste(&as_book("一".to_owned(), "一\n二".to_owned()))
            .expect("kept");
        let own = dir.join("mine.txt");
        std::fs::write(&own, "我的").expect("written");

        kept.remove(&path);
        assert!(!path.exists());
        kept.remove(&own);
        assert!(own.exists());
    }

    /// A copy is one however its path is written: whole, or from the
    /// directory the reader is in.
    #[test]
    fn a_copy_named_from_the_working_directory_is_one() {
        for dir in [
            std::path::absolute("copies").expect("a path"),
            "copies".into(),
        ] {
            let kept = Kept::at(dir);
            let whole = std::path::absolute("copies/a.html").expect("a path");

            assert!(kept.holds(Path::new("copies/a.html")));
            assert!(kept.holds(&whole));
            assert!(!kept.holds(Path::new("a.html")));
            assert!(!kept.holds(Path::new("copies/more/a.html")));
            assert!(!kept.holds(Path::new("")));
        }
    }

    /// A copy says what it is called, and a page where it was read from,
    /// also an address the markup has to escape; one that does not read says
    /// neither.
    #[test]
    fn a_copy_says_what_it_is_called_and_where_it_is_from() {
        let kept = Kept::at(temp_dir("kept-described"));
        let page = article(&page_html(), URL).expect("an article");
        kept.keep_page(URL, &page.html);
        let page = kept.find(URL).expect("found");
        let paste =
            (kept.keep_paste(&as_book("床前明月光".to_owned(), "床前".to_owned()))).expect("kept");
        let broken = page.with_file_name("broken.html");
        std::fs::write(&broken, [0xff, 0xfe]).expect("written");

        assert_eq!(
            described(&page),
            ("颱風來襲".to_owned(), Some(URL.to_owned()))
        );
        assert_eq!(described(&paste), ("床前明月光".to_owned(), None));
        assert_eq!(described(&broken), (String::new(), None));
    }
}

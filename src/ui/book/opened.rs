//! The book being read, and which chapter of it is open.
//!
//! A book is what the reader holds; a chapter is what it reads. Every way
//! in produces one - a file opens as itself, a pasted text or a page as a
//! book of one chapter - so nothing below here has to ask where a text came
//! from, except an export, which is named beside the file a book was read
//! out of. That file is held here, with the book, so opening another book
//! in its place lets go of both.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use crate::client::queue::job::title_of;
use crate::reader::{Book, Chapter, PageDirection, TocEntry};
use bevy_ecs::prelude::Resource;

/// The book, and which of its chapters is open.
#[derive(Debug, Default, Resource)]
pub struct Opened {
    book: Book,
    chapter: usize,
    /// The file the book was read out of, where there is one.
    source: Option<PathBuf>,
}

impl Opened {
    /// A reader holding `book`, open at `chapter` if the book holds one,
    /// else at its first.
    #[must_use]
    pub const fn opened_at(book: Book, chapter: usize) -> Self {
        let chapter = if chapter < book.chapters.len() {
            chapter
        } else {
            0
        };
        Self {
            book,
            chapter,
            source: None,
        }
    }

    /// The same, read out of the file at `source`.
    #[must_use]
    pub fn read_from(self, source: Option<PathBuf>) -> Self {
        Self { source, ..self }
    }

    /// The file the book was read out of, which an export is named beside.
    #[must_use]
    pub fn source(&self) -> Option<&Path> {
        self.source.as_deref()
    }

    /// What the book is called.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.book.title
    }

    /// The whole book, which is what an export writes out.
    #[must_use]
    pub const fn book(&self) -> &Book {
        &self.book
    }

    /// The open chapter, or nothing for a book with no chapters at all.
    #[must_use]
    pub fn chapter(&self) -> Option<&Chapter> {
        self.book.chapters.get(self.chapter)
    }

    /// What the open chapter is called, or nothing where it has no name.
    #[must_use]
    pub fn chapter_name(&self) -> &str {
        self.chapter()
            .and_then(|chapter| chapter.title.as_deref())
            .unwrap_or_default()
    }

    /// What the chapter at `index` is called, as [`title_of`] says.
    #[must_use]
    pub fn chapter_title(&self, index: usize) -> Cow<'_, str> {
        self.book
            .chapters
            .get(index)
            .map(|chapter| title_of(chapter, index))
            .unwrap_or_default()
    }

    /// Opens the chapter at `index`, which is [`Library`]'s to say: the
    /// document read through must move with it.
    ///
    /// [`Library`]: crate::ui::book::library::Library
    pub const fn open_at(&mut self, index: usize) {
        self.chapter = index;
    }

    /// What the chapter at `index` says, for a job that speaks a chapter
    /// nobody has open.
    #[must_use]
    pub fn chapter_text(&self, index: usize) -> Option<&str> {
        self.book
            .chapters
            .get(index)
            .map(|chapter| chapter.text.as_str())
    }

    /// Its table of contents, flattened.
    #[must_use]
    pub fn contents(&self) -> &[TocEntry] {
        &self.book.contents
    }

    /// Which chapter is open, counted from zero.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.chapter
    }

    /// How many chapters the book holds.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.book.chapters.len()
    }

    /// Which way its pages progress.
    #[must_use]
    pub const fn direction(&self) -> PageDirection {
        self.book.direction
    }
}

#[cfg(test)]
mod tests {
    use crate::reader::{Book, Chapter};

    use super::Opened;

    fn chapter(title: &str, text: &str) -> Chapter {
        let mut chapter = Chapter::from_text(text.to_owned());
        chapter.title = Some(title.to_owned());
        chapter
    }

    pub fn two_chapter_book() -> Book {
        Book {
            title: "傾城之戀".to_owned(),
            chapters: vec![
                chapter("第一章", "今天天氣很好。"),
                chapter("第二章", "你好。"),
            ],
            ..Book::default()
        }
    }

    #[test]
    fn a_book_opens_at_its_first_chapter() {
        let opened = Opened::opened_at(two_chapter_book(), 0);

        assert_eq!(opened.index(), 0);
        assert_eq!(opened.count(), 2);
        assert_eq!(
            opened.chapter().and_then(|c| c.title.as_deref()),
            Some("第一章")
        );
    }

    #[test]
    fn a_book_with_no_chapters_has_none_open() {
        let opened = Opened::opened_at(Book::default(), 0);

        assert!(opened.chapter().is_none());
        assert_eq!(opened.count(), 0);
    }
}

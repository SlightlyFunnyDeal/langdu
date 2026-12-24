//! An archive opened once, and everything asked of it.
//!
//! Reading an EPUB begins by parsing its container, its package document,
//! and its manifest, and a reader wants three things out of one file: the
//! book, its narration, and its English. [`Opened`] is that parse, shared
//! by all three rather than paid once each - which on a book of gigabytes
//! is what opening it costs.
//!
//! The narration may be stopped partway, since an archive hands its clips
//! over in one call and a reader may cancel the import.

use std::io::{Read, Seek};

use crate::reader::Book;
use rbook::Epub;

use crate::epub::container;
use crate::epub::error::Error;
use crate::epub::narration::{self, Imported, Narrated, Wanted};
use crate::epub::translation::{self, Translated};

/// An EPUB, parsed once and asked as often as the caller likes.
#[derive(Debug)]
pub struct Opened {
    epub: Epub,
}

impl Opened {
    /// Parses `source` as an EPUB.
    ///
    /// `source` is whatever the caller opened it as - the bytes in a
    /// [`Cursor`](std::io::Cursor), or a file it opened itself. Only what
    /// the archive is asked for is read, so holding this costs the
    /// container rather than the book.
    ///
    /// # Errors
    ///
    /// [`Error::Container`] if it is not an EPUB.
    pub fn read(source: impl Read + Seek + 'static) -> Result<Self, Error> {
        Ok(Self {
            epub: Epub::read(source).map_err(|why| Error::Container(why.to_string()))?,
        })
    }

    /// The book: the chapters in reading order, the contents resolved to
    /// positions in them, and the pictures they name.
    ///
    /// # Errors
    ///
    /// [`Error::Missing`] if the reading order names a document the
    /// archive does not hold, and [`Error::Empty`] if the book holds no
    /// chapter at all.
    pub fn book(&self) -> Result<Book, Error> {
        container::walk(&self.epub)
    }

    /// The narration it carries, handing each wanted sentence and its clip
    /// to `takes`.
    ///
    /// `wants` is asked first, with the sentence alone: answering `false`
    /// leaves that pair's clip unread, which is what makes reopening a
    /// book whose audio is already held cost nothing.
    #[must_use]
    #[cfg(test)]
    pub fn narration(
        &self,
        mut wants: impl FnMut(&str) -> bool,
        takes: impl FnMut(Narrated),
    ) -> Imported {
        self.narration_stoppable(|sentence| Wanted::from(wants(sentence)), takes)
    }

    /// The same, for a caller that may stop partway: an import a reader can
    /// cancel answers [`Wanted::Stop`], and no clip past that point is read.
    #[must_use]
    pub fn narration_stoppable(
        &self,
        wants: impl FnMut(&str) -> Wanted,
        takes: impl FnMut(Narrated),
    ) -> Imported {
        narration::walk(&self.epub, wants, takes)
    }

    /// The English it carries, handing each wanted sentence and its
    /// translation to `takes`.
    #[must_use]
    pub fn translation(
        &self,
        wants: impl FnMut(&str) -> bool,
        takes: impl FnMut(Translated),
    ) -> Imported {
        translation::walk(&self.epub, wants, takes)
    }
}

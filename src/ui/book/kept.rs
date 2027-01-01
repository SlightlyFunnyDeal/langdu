//! The copies a session keeps of what it opens that is no file of the
//! reader's - a web article, a pasted text - and none under `--no-cache`.

use std::path::{Path, PathBuf};

use crate::client::kept::Kept;
use crate::reader::Book;
use bevy_ecs::prelude::Resource;

/// Where copies are kept, if they are.
#[derive(Resource, Debug, Default, Clone)]
pub struct Copies(Option<Kept>);

impl Copies {
    /// Copies kept by `kept`, or none at all.
    #[must_use]
    pub const fn new(kept: Option<Kept>) -> Self {
        Self(kept)
    }

    /// Where they are kept, if they are.
    #[must_use]
    pub const fn as_kept(&self) -> Option<&Kept> {
        self.0.as_ref()
    }

    /// Where the copy of the page at `url` is, if one is kept.
    #[must_use]
    pub fn find(&self, url: &str) -> Option<PathBuf> {
        self.0.as_ref()?.find(url)
    }

    /// The book the copy of the page at `url` is, if one is kept: or why
    /// that copy does not open.
    #[must_use]
    pub fn open(&self, url: &str) -> Option<Result<Book, String>> {
        self.find(url).map(|copy| crate::client::kept::open(&copy))
    }

    /// Every copy kept, in no order.
    #[must_use]
    pub fn copies(&self) -> Vec<PathBuf> {
        self.0.as_ref().map(Kept::copies).unwrap_or_default()
    }

    /// Whether `path` names a kept copy rather than a reader's own file.
    #[must_use]
    pub fn holds(&self, path: &Path) -> bool {
        self.0.as_ref().is_some_and(|kept| kept.holds(path))
    }

    /// Keeps `text`, titled `title`, as the page at `url`.
    pub fn keep_text(&self, url: &str, title: &str, text: &str) {
        if let Some(kept) = &self.0 {
            kept.keep_text(url, title, text);
        }
    }

    /// The kept copy of what `origin` names: the copy itself, or the copy
    /// of the page it is the address of.
    #[must_use]
    pub fn copy_of(&self, origin: &Path) -> Option<PathBuf> {
        if self.holds(origin) {
            return Some(origin.to_owned());
        }
        crate::client::open::page_named(origin).and_then(|url| self.find(url))
    }

    /// Takes the kept copy at `path` away.
    pub fn remove(&self, path: &Path) {
        if let Some(kept) = &self.0 {
            kept.remove(path);
        }
    }

    /// Keeps `book`, a pasted text, answering where.
    #[must_use]
    pub fn keep_paste(&self, book: &Book) -> Option<PathBuf> {
        self.0.as_ref()?.keep_paste(book)
    }
}

#[cfg(test)]
pub(crate) mod tests;

//! What still names a kept copy - the books read before, the articles saved
//! for later and the saved words, each of which opens it by its origin - and
//! the copies nothing does, whose only way back is the list they are put on.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy_ecs::prelude::Res;
use bevy_ecs::system::SystemParam;

use crate::client::kept::described;
use crate::ui::book::kept::Copies;
use crate::ui::book::position::Recent;
use crate::ui::chrome::news::ReadLater;
use crate::ui::reading::saved::Saved;

/// The kept copies, and the lists beside the books read before that may
/// name one.
#[derive(SystemParam)]
pub struct Naming<'w> {
    pub copies: Res<'w, Copies>,
    later: Res<'w, ReadLater>,
    saved: Res<'w, Saved>,
}

impl Naming<'_> {
    /// The copies `books`, the articles saved for later and the saved words
    /// name.
    ///
    /// Told by where each copy is, since one list may name it by its page's
    /// address and another by its own path; the origins are gathered first,
    /// as many words share one and each is looked for on the disk, and as
    /// they are spelled, for the reason [`Recent::is_from`] gives.
    pub fn named<'a>(&self, books: impl Iterator<Item = &'a Recent>) -> HashSet<PathBuf> {
        let words = self.saved.words().saved().iter();
        let origins: HashSet<&OsStr> = (books.map(|book| book.origin.as_os_str()))
            .chain(
                self.later
                    .items()
                    .iter()
                    .map(|saved| OsStr::new(&saved.url)),
            )
            .chain(words.map(|word| OsStr::new(&word.origin)))
            .collect();
        (origins.into_iter())
            .filter_map(|origin| self.copies.copy_of(Path::new(origin)))
            .collect()
    }

    /// A row for each copy that neither `books` nor another list names, the
    /// one kept last first: one whose bookmark went with the cache directory,
    /// or that was saved for later, never opened and taken off.
    pub fn unlisted(&self, books: &[Recent]) -> Vec<Recent> {
        let named = self.named(books.iter());
        let mut rows: Vec<Recent> = (self.copies.copies().into_iter())
            .filter(|copy| !named.contains(copy))
            .map(|copy| self.row_of(copy))
            .collect();
        rows.sort_by(|one, other| {
            (other.read_at.cmp(&one.read_at)).then_with(|| one.origin.cmp(&other.origin))
        });
        rows
    }

    /// `copy` as a book read before that has no bookmark: opened by its
    /// page's address where that finds it, so it can be fetched again, else
    /// as the copy it is.
    fn row_of(&self, copy: PathBuf) -> Recent {
        let (title, url) = described(&copy);
        let kept_at = std::fs::metadata(&copy).and_then(|copy| copy.modified());
        let origin = url
            .filter(|url| self.copies.find(url).as_ref() == Some(&copy))
            .map_or(copy, PathBuf::from);
        Recent {
            origin,
            title,
            chapter: String::new(),
            read_at: kept_at.unwrap_or(SystemTime::UNIX_EPOCH),
            files: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;

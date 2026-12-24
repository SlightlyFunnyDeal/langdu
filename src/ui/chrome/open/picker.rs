//! The file field: a picker over a directory, opened where the last book
//! came from, its books set apart from the rest of what is listed.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Entity, On, ResMut};
use plurimus::ui::ValueChange;

use super::Opening;
use crate::ui::book::kept::Copies;
use crate::ui::book::position::Shelf;
use crate::ui::chrome::form::{picker, started_in};
use crate::ui::chrome::keys::TakesKeys;
use crate::ui::chrome::layout::{growing, placed};
use crate::ui::chrome::theme::Theme;
use crate::ui::chrome::toast::Toasts;

/// What the reader can open, by extension.
const BOOKS: [&str; 2] = ["epub", "txt"];

/// Whether `path` names a file the reader can open.
fn is_book(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            BOOKS
                .iter()
                .any(|book| extension.eq_ignore_ascii_case(book))
        })
}

/// Where the picker opens: the directory of the book open, `open`, else of
/// the book read last, else where the reader was started. A page or a kept
/// copy has no directory of the reader's own, so it is passed over.
#[must_use]
pub fn picked_from(open: Option<&Path>, shelf: &Shelf, copies: &Copies) -> PathBuf {
    let read = shelf.books().iter().map(|recent| recent.origin.as_path());
    open.into_iter()
        .chain(read)
        .filter(|origin| crate::client::open::page_named(origin).is_none())
        .filter(|origin| !copies.holds(origin))
        .find_map(|origin| origin.parent().map(Path::to_owned))
        .unwrap_or_else(started_in)
}

/// Spawns the picker under `inside`, opened on `start`, its books set
/// apart in the theme's `openable`.
pub(super) fn spawn_picker(commands: &mut Commands, inside: Entity, start: PathBuf, theme: &Theme) {
    commands
        .spawn((
            picker(start, theme, is_book),
            TakesKeys,
            placed(),
            growing(),
            ChildOf(inside),
        ))
        .observe(open_picked);
}

fn open_picked(chosen: On<ValueChange<PathBuf>>, mut opening: Opening, mut toasts: ResMut<Toasts>) {
    opening.open_file(&chosen.value, &mut toasts);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_book, picked_from};
    use crate::ui::book::kept::Copies;
    use crate::ui::book::position::Shelf;
    use crate::ui::chrome::form::started_in;

    /// A book open from a file, with no bookmark yet, is where the picker
    /// opens.
    #[test]
    fn the_picker_opens_by_the_book_open() {
        let open = Path::new("/books/張愛玲/傾城之戀.epub");

        let start = picked_from(Some(open), &Shelf::default(), &Copies::default());

        assert_eq!(start, Path::new("/books/張愛玲"));
    }

    /// A page open has no directory: the picker opens where it would with
    /// nothing open.
    #[test]
    fn a_page_open_leaves_the_picker_where_it_was() {
        let open = Path::new("https://www.twreporter.org/a/example");

        let start = picked_from(Some(open), &Shelf::default(), &Copies::default());

        assert_eq!(start, started_in());
    }

    #[test]
    fn an_epub_or_a_text_is_a_book_whatever_its_case() {
        assert!(is_book(Path::new("傾城之戀.epub")));
        assert!(is_book(Path::new("notes.TXT")));
        assert!(!is_book(Path::new("cover.jpg")));
        assert!(!is_book(Path::new("README")));
    }
}

//! The books left for another this session, which going back returns to once
//! the jumps within the open one are used up.

use std::path::{Path, PathBuf};

use bevy_ecs::prelude::{Res, ResMut, Resource};

use crate::client::files;
use crate::ui::book::fetch::Fetching;

/// Where each book left this session was opened from.
#[derive(Debug, Default, Resource)]
pub struct Trail {
    /// The one left last is the last.
    came_from: Vec<PathBuf>,
    /// Whether the last is being gone back to. A book opened again by hand
    /// is not: the one it was opened from is left as any other is.
    is_going_back: bool,
}

impl Trail {
    /// Where the book before the open one was opened from, if there was one.
    /// It stays the last until [`step`](Self::step) is told it is open, so
    /// one that does not open can be gone back to again.
    pub fn go_back(&mut self) -> Option<PathBuf> {
        let origin = self.came_from.last().cloned();
        self.is_going_back = origin.is_some();
        origin
    }

    /// Follows the reader from the book opened from `left` to the one opened
    /// from `opened`. A text opened from nowhere cannot be opened again, and
    /// a page fetched again in its own place is not left.
    ///
    /// Compared letter for letter: a path takes an address for the same with
    /// a slash after it, which is another page.
    pub fn step(&mut self, left: Option<&Path>, opened: Option<&Path>) {
        let opened = opened.map(Path::as_os_str);
        let is_going_back = std::mem::take(&mut self.is_going_back);
        let last = self.came_from.last().map(|last| last.as_os_str());
        if is_going_back && last == opened {
            self.came_from.pop();
        } else if left.map(Path::as_os_str) != opened {
            self.came_from.extend(left.map(Path::to_owned));
        }
    }
}

/// Lets go of a going back that nothing is coming of - a file that would not
/// open, a fetch that failed or was cancelled - so that the same book opened
/// by hand later is not taken for it.
pub fn settle_going_back(fetching: Option<Res<Fetching>>, mut trail: ResMut<Trail>) {
    if trail.is_going_back && fetching.is_none() && !files::is_awaiting_book() {
        trail.is_going_back = false;
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::Trail;

    const A: &str = "https://news.example/a";
    const B: &str = "/books/b.epub";
    const C: &str = "/books/c.epub";

    fn stepped(steps: &[(Option<&str>, Option<&str>)]) -> Trail {
        let mut trail = Trail::default();
        for (left, opened) in steps {
            trail.step(left.map(Path::new), opened.map(Path::new));
        }
        trail
    }

    #[test]
    fn the_book_left_last_is_gone_back_to_first() {
        let mut trail = stepped(&[(Some(A), Some(B)), (Some(B), Some(C))]);

        assert_eq!(trail.go_back(), Some(PathBuf::from(B)));
        trail.step(Some(Path::new(C)), Some(Path::new(B)));
        assert_eq!(trail.go_back(), Some(PathBuf::from(A)));
        trail.step(Some(Path::new(B)), Some(Path::new(A)));
        assert_eq!(trail.go_back(), None);
    }

    /// One that did not open is still the last, and another opened instead
    /// is no going back.
    #[test]
    fn a_book_that_did_not_open_is_still_the_last() {
        let mut trail = stepped(&[(Some(A), Some(B))]);

        assert_eq!(trail.go_back(), Some(PathBuf::from(A)));
        trail.step(Some(Path::new(B)), Some(Path::new(C)));

        assert_eq!(trail.go_back(), Some(PathBuf::from(B)));
        trail.step(Some(Path::new(C)), Some(Path::new(B)));
        assert_eq!(trail.go_back(), Some(PathBuf::from(A)));
    }

    #[test]
    fn a_text_from_nowhere_is_not_gone_back_to() {
        let mut trail = stepped(&[(Some(A), None), (None, Some(B))]);

        assert_eq!(trail.go_back(), Some(PathBuf::from(A)));
    }

    #[test]
    fn a_page_fetched_again_is_not_left() {
        let mut trail = stepped(&[(Some(A), Some(A))]);

        assert_eq!(trail.go_back(), None);
    }

    #[test]
    fn an_address_with_a_slash_after_it_is_another_page() {
        let slashed = format!("{A}/");
        let mut trail = stepped(&[(Some(A), Some(&slashed))]);

        assert_eq!(trail.go_back(), Some(PathBuf::from(A)));
    }
}

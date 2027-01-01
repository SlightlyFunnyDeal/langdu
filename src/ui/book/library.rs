//! Turning the pages of a book: which chapter is open, where a new one is
//! entered from, and what a key does to either.
//!
//! Apart from the book itself, because the seam is the point: what
//! `Reading` holds is always the chapter `Opened` names, and neither can be
//! written without the other.

use std::path::{Path, PathBuf};

use crate::client::kept::Kept;
use crate::client::open::source_of;
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};

use crate::reader::Book;
use crate::ui::book::kept::Copies;

use crate::common::command::{Args, Outcome};
use crate::common::words::is_word;
use crate::ui::book::opened::Opened;
use crate::ui::book::position::{Bookmarks, Place, Shelf};
use crate::ui::book::trail::Trail;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::open::Opening;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::Jobs;
use crate::ui::reading::navigate::Focus;
use crate::ui::reading::state::Reading;
use rust_i18n::t;

/// Where the focus is put later in the frame: where a chapter just opened
/// is entered from, or the word a pause stopped on.
///
/// A crossing is an ordinary chapter change plus this, because what the
/// reader wanted differs: turning back wants the end of what came before,
/// and a voice reading on wants to carry on reading. It is consumed by the
/// systems that settle a new chapter, after the ones that reset it.
#[derive(Debug, Default, PartialEq, Eq, Resource)]
pub enum Landing {
    /// Nothing pending: the chapter opened at its top and stays there.
    #[default]
    Nothing,
    /// At the top, reading on: the voice crossed the boundary itself, so
    /// the reading is carried over rather than stopped.
    Reading,
    /// At the end, which is where a reader turning back arrives.
    End,
    /// At the byte named: where a book or a chapter was left, a place
    /// opened by name, or the word a pause stopped on.
    At(usize),
}

/// The book and the chapter read out of it, which move together.
///
/// One seam rather than two resources a caller could write half of: a
/// chapter is opened here or not at all, so what [`Reading`] holds is
/// always the chapter [`Opened`] names.
#[derive(SystemParam)]
pub struct Library<'w> {
    opened: ResMut<'w, Opened>,
    reading: ResMut<'w, Reading>,
    landing: ResMut<'w, Landing>,
    jobs: ResMut<'w, Jobs>,
    bookmarks: ResMut<'w, Bookmarks>,
    shelf: ResMut<'w, Shelf>,
    trail: ResMut<'w, Trail>,
    copies: Res<'w, Copies>,
}

impl Library<'_> {
    /// Opens `book`, read from `origin` - a file or a page - where it was
    /// read from anything, replacing whatever was held: where it was last
    /// left, or at its first chapter.
    pub fn open_book(&mut self, book: Book, origin: Option<PathBuf>) {
        if self.bookmarks.put_down(&self.opened) {
            self.shelf.mark_stale();
        }
        self.trail.step(self.bookmarks.origin(), origin.as_deref());
        let dir = self.bookmarks.dir().map(Path::to_owned);
        let (bookmarks, opened, left_at) = shelved(book, dir, origin, self.copies.as_kept());
        *self.bookmarks = bookmarks;
        *self.opened = opened;
        // The queue's chapter jobs are the book being put down's, and
        // nothing above here could say which of them still means anything.
        self.jobs.forget_open();
        self.read_open_chapter();
        if let Some(place) = left_at {
            *self.landing = Landing::At(place.offset);
        }
    }

    /// The chapter beside the open one, or why there is none.
    fn beside(&self, forward: bool) -> Result<usize, Outcome> {
        let last = self.opened.count().saturating_sub(1);
        let at = self.opened.index();
        match forward {
            true if at >= last => Err(Outcome::refused(t!("chapter.at-last"))),
            true => Ok(at + 1),
            false if at == 0 => Err(Outcome::refused(t!("chapter.at-first"))),
            false => Ok(at - 1),
        }
    }

    /// Reads straight on into the chapter beside the open one, or says why
    /// there is none. Going on, the chapter left was read to its end, so it
    /// opens at its top the next time.
    fn step(&mut self, forward: bool) -> Outcome {
        let left = self.opened.index();
        let wanted = match self.beside(forward) {
            Ok(wanted) => wanted,
            Err(refused) => return refused,
        };
        self.open_chapter(wanted);
        if forward {
            self.bookmarks.finish(left);
        }
        Outcome::Done
    }

    /// Which byte of `chapter` a reader returns to: where it was left this
    /// session, or its top if it was not. The open chapter's is its top.
    #[must_use]
    pub fn left_in(&self, chapter: usize) -> usize {
        let left = (chapter != self.opened.index()).then(|| self.bookmarks.left_in(chapter));
        left.flatten().unwrap_or(0)
    }

    /// Returns to the chapter beside the open one, or says why there is
    /// none.
    fn return_beside(&mut self, forward: bool) -> Outcome {
        match self.beside(forward) {
            Ok(wanted) => {
                self.enter(wanted, self.left_in(wanted));
                Outcome::Done
            }
            Err(refused) => refused,
        }
    }

    /// The file or page the open book was opened from, if any.
    #[must_use]
    pub fn origin(&self) -> Option<&Path> {
        self.bookmarks.origin()
    }

    /// The open book.
    #[must_use]
    pub fn book(&self) -> &Book {
        self.opened.book()
    }

    /// Where copies of what is opened are kept.
    #[must_use]
    pub fn copies(&self) -> &Copies {
        &self.copies
    }

    /// Forgets where the book named `book` was left: one whose text is
    /// gone, replaced under the same origin.
    pub fn forget(&mut self, book: u64) {
        if self.bookmarks.forget(book) {
            self.shelf.mark_stale();
        }
    }

    /// What is being read, which is the open chapter.
    #[must_use]
    pub fn reading(&self) -> &Reading {
        &self.reading
    }

    /// Opens the chapter beside this one, entered from the edge the
    /// reader crossed: forwards at the top, backwards at the end.
    pub fn cross(&mut self, forward: bool) -> Outcome {
        let crossed = self.step(forward);
        if !forward && matches!(crossed, Outcome::Done) {
            *self.landing = Landing::End;
        }
        crossed
    }

    /// The same, a sentence at a time: back, it lands on the first word of
    /// the last sentence holding one, where a sentence step back arrives,
    /// rather than on the chapter's last word.
    pub fn cross_by_sentence(&mut self, forward: bool) -> Outcome {
        let crossed = self.cross(forward);
        if !forward && matches!(crossed, Outcome::Done) {
            let last = self.reading.last_worded_sentence();
            if let Some(span) = last.and_then(|at| self.reading.sentence_span(at)) {
                *self.landing = Landing::At(span.start);
            }
        }
        crossed
    }

    /// Into the chapter after, or back into the nearest before holding a
    /// word, carrying a reading over the boundary rather than stopping at
    /// it: a chapter that is only a picture has no sentence to go back to.
    ///
    /// Apart from [`Library::cross`] because only a voice can say the
    /// reading crossed: a page turned by hand into the next chapter is
    /// not one, and a flag set by both would stay set after it.
    pub fn carry_reading_across(&mut self, forward: bool) -> Outcome {
        let crossed = if forward {
            self.step(true)
        } else {
            self.step_to_words_before()
        };
        if matches!(crossed, Outcome::Done) {
            *self.landing = Landing::Reading;
        }
        crossed
    }

    /// Opens the nearest chapter before this one that holds a word, or says
    /// that there is none.
    fn step_to_words_before(&mut self) -> Outcome {
        let mut before = (0..self.opened.index()).rev();
        let worded = |at: &usize| self.opened.chapter_text(*at).is_some_and(is_word);
        let Some(wanted) = before.find(worded) else {
            return Outcome::refused(t!("chapter.at-first"));
        };
        self.open_chapter(wanted);
        Outcome::Done
    }

    /// Jumps to what a place names, entered at the byte it points to, keeping
    /// the place jumped from for [`jump_back`].
    pub fn open_place(&mut self, chapter: usize, offset: usize) {
        self.bookmarks.jump();
        self.enter(chapter, offset);
    }

    /// Goes to the byte at `offset` of `chapter`, which is no jump: going
    /// back does not return to where the reader was.
    pub fn enter(&mut self, chapter: usize, offset: usize) {
        self.open_chapter(chapter);
        *self.landing = Landing::At(offset);
    }

    /// Opens the chapter at `index` at its top, if the book holds one,
    /// noting where the one open was left.
    ///
    /// Written only where it moves, since the borrow is what marks both
    /// resources changed and everything the page is built from is rebuilt
    /// from that.
    fn open_chapter(&mut self, index: usize) {
        if index >= self.opened.count() || index == self.opened.index() {
            return;
        }
        self.bookmarks.leave(self.opened.index());
        self.opened.open_at(index);
        self.read_open_chapter();
    }

    /// Reads the chapter now open. A landing still pending was meant for the
    /// text before it, and is let go of.
    fn read_open_chapter(&mut self) {
        *self.landing = Landing::Nothing;
        match self.opened.chapter() {
            Some(chapter) => self.reading.open_chapter(chapter),
            None => self.reading.open(String::new()),
        }
    }
}

/// `book`, read from `origin` and open at the chapter it was last left
/// in, with the bookmarks kept for it under `dir`, and the place it was
/// left at, if it was.
pub fn shelved(
    book: Book,
    dir: Option<PathBuf>,
    origin: Option<PathBuf>,
    kept: Option<&Kept>,
) -> (Bookmarks, Opened, Option<Place>) {
    let source = origin
        .as_deref()
        .and_then(|origin| source_of(origin, kept))
        .map(Path::to_owned);
    let bookmarks = Bookmarks::for_book(dir, &book, origin);
    let left_at = bookmarks.remembered();
    let opened =
        Opened::opened_at(book, left_at.map_or(0, |place| place.chapter)).read_from(source);
    (bookmarks, opened, left_at)
}

/// Puts the focus where a chapter was entered at, or where a pause
/// stopped, after the system that resets a new chapter to its top has had
/// its say.
///
/// A reader turning back off the first page wants the last page of what
/// came before rather than its first, and a book reopened wants the word
/// it was left on.
pub fn land(mut landing: ResMut<Landing>, reading: Res<Reading>, mut focus: ResMut<Focus>) {
    let at = match *landing {
        Landing::Nothing | Landing::Reading => return,
        Landing::End => reading.focusable().len().checked_sub(1),
        Landing::At(byte) => reading.word_at(byte),
    };
    if let Some(word) = at {
        focus.move_to(word);
    }
    *landing = Landing::Nothing;
}

impl Landing {
    /// Whether a reading was carried across a chapter boundary, which is
    /// asked once and clears the flag: the crossing is one event.
    pub const fn took_the_reading_across(&mut self) -> bool {
        let crossed = matches!(self, Self::Reading);
        if crossed {
            *self = Self::Nothing;
        }
        crossed
    }
}

/// Opens the next chapter, where it was left if it was.
pub fn next_chapter(_: In<Args>, mut library: Library) -> Outcome {
    library.return_beside(true)
}

/// Opens the previous chapter, where it was left if it was.
pub fn previous_chapter(_: In<Args>, mut library: Library) -> Outcome {
    library.return_beside(false)
}

/// Goes back to where the last jump within the open book was made, and
/// pressed again to the one before it; with none left, to the book before
/// this one, where it was left.
pub fn jump_back(
    _: In<Args>,
    mut opening: Opening,
    registry: Res<Registry>,
    mut toasts: ResMut<Toasts>,
) -> Outcome {
    let library = opening.library_mut();
    if let Some(place) = library.bookmarks.back() {
        library.enter(place.chapter, place.offset);
        return Outcome::Done;
    }
    let Some(origin) = library.trail.go_back() else {
        return Outcome::refused(t!("jump.none"));
    };
    opening.open_origin(&registry, &origin, &mut toasts);
    Outcome::Done
}

#[cfg(test)]
mod tests;

/// What a chapter key does, driven the way a reader drives it.
#[cfg(test)]
mod chapters {
    use crate::ui::book::opened::Opened;
    use crate::ui::test_harness::{
        fixture_book, headless_book_app, hold_key, reading, run_command, said, settle,
    };
    use plurimus::testing::character;

    fn opened(app: &bevy_app::App) -> &Opened {
        app.world().resource::<Opened>()
    }

    #[test]
    fn a_book_given_on_the_command_line_is_open_before_a_key_is_pressed() {
        let app = headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好。"])));

        assert_eq!(reading(&app).document().text(), "今天天氣很好。");
        assert_eq!(opened(&app).index(), 0);
    }

    #[test]
    fn the_next_chapter_replaces_what_is_being_read() {
        let mut app = headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好。"])));

        run_command(&mut app, "chapter-next");

        assert_eq!(opened(&app).index(), 1);
        assert_eq!(reading(&app).document().text(), "你好。");
    }

    /// Each chapter is a load, so a key held on one turns one.
    #[test]
    fn a_held_chapter_key_turns_one_chapter() {
        let mut app =
            headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好。", "再見。"])));

        hold_key(&mut app, character(']'), 3);
        settle(&mut app);

        assert_eq!(opened(&app).index(), 1);
    }

    #[test]
    fn a_chapter_beyond_either_end_is_refused_by_name() {
        let mut app = headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好。"])));

        run_command(&mut app, "chapter-previous");
        assert_eq!(said(&app), Some("已是第一章"));

        run_command(&mut app, "chapter-next");
        run_command(&mut app, "chapter-next");
        assert_eq!(said(&app), Some("已是最後一章"));
        assert_eq!(opened(&app).index(), 1);
    }
}

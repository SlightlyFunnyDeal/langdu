//! Where a reader was left, kept between sessions.
//!
//! One small file per book, named by what `crate::common::naming` calls the
//! book - so a place written here is found again whichever copy of the
//! book is opened.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use web_time::{Instant, SystemTime};

use crate::reader::Book;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{MessageReader, Res, ResMut, Resource};

use crate::client::files::{self, read_text, write_whole};
use crate::common::command::IN_A_PAGE;
use crate::common::naming::{book_name, named};
use crate::ui::book::opened::Opened;
use crate::ui::reading::navigate::Focused;
use crate::ui::voice::transport::Transport;

/// Where in a book a reader had got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// Which chapter, counted from zero.
    pub chapter: usize,
    /// Which byte of it: where the sentence being read aloud starts, or
    /// else where the focus rested.
    pub offset: usize,
}

/// Where the open book was left.
#[derive(Debug, Default, Resource)]
pub struct Bookmarks {
    dir: Option<PathBuf>,
    book: Option<u64>,
    /// The file or page the book was opened from, which a list of books
    /// read before opens it again by.
    origin: Option<PathBuf>,
    /// Where the reader is now, which is written down only on leaving.
    at: Option<Place>,
    /// The last place written down, so the same one is not written twice.
    written: Option<Place>,
    /// When it was.
    written_at: Option<Instant>,
    /// Which byte each chapter left this session was left at, which is not
    /// written down: a book reopens at its one place.
    left: HashMap<usize, usize>,
    /// Where the reader was at each jump not gone back from, the last one's
    /// last. Another book opened starts with none.
    jumped_from: Vec<Place>,
}

impl Bookmarks {
    /// Bookmarks for `book`, opened from `origin` and kept under `dir`
    /// between sessions.
    ///
    /// A book with no chapters is not a book anything can be remembered
    /// of, and neither is one with nowhere to write.
    #[must_use]
    pub fn for_book(dir: Option<PathBuf>, book: &Book, origin: Option<PathBuf>) -> Self {
        let book = (!book.chapters.is_empty()).then(|| book_name(book));
        let mut bookmarks = Self {
            dir,
            book,
            origin,
            at: None,
            written: None,
            written_at: None,
            left: HashMap::new(),
            jumped_from: Vec::new(),
        };
        // A saved word opens its book at the word in the same frame, and the
        // chapter keys still return to where the book was left.
        bookmarks.at = bookmarks.remembered();
        bookmarks
    }

    /// Where bookmarks are kept, if they are.
    #[must_use]
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The file or page the open book came from, where it came from one.
    #[must_use]
    pub fn origin(&self) -> Option<&Path> {
        self.origin.as_deref()
    }

    /// Where this book was last left, if it was.
    #[must_use]
    pub fn remembered(&self) -> Option<Place> {
        let read = read_text(&self.file()?).ok()?;
        let (chapter, offset) = read.lines().next()?.trim().split_once(' ')?;
        Some(Place {
            chapter: chapter.parse().ok()?,
            offset: offset.parse().ok()?,
        })
    }

    /// Writes `place` down, so the next session opens there, with what a
    /// list of books read before shows of it: where the book came from,
    /// its title and the chapter's.
    ///
    /// A place that cannot be written is not reported to the reader:
    /// failing to save a bookmark is not worth interrupting a reading
    /// over, and the reading itself is unaffected. It is written to the
    /// log, since a book that will not remember where it was left is worth
    /// being able to look up afterwards. Says whether it was written.
    pub fn remember(&self, place: Place, opened: &Opened) -> bool {
        let Some(file) = self.file() else {
            return false;
        };
        let origin = self
            .origin
            .as_deref()
            .map(Path::display)
            .map(|origin| origin.to_string())
            .unwrap_or_default();
        let lines = format!(
            "{} {}\n{origin}\n{}\n{}",
            place.chapter,
            place.offset,
            opened.title(),
            opened.chapter_name()
        );
        let written = write_whole(&file, lines.as_bytes());
        if let Err(why) = &written {
            tracing::warn!(file = %file.display(), %why, "the place was not written");
        }
        written.is_ok()
    }

    /// Writes down where the book was left as another is opened in its
    /// place, which is leaving it as much as quitting is, and says whether
    /// it did.
    pub fn put_down(&self, opened: &Opened) -> bool {
        self.at
            .filter(|at| self.written != Some(*at))
            .is_some_and(|place| self.remember(place, opened))
    }

    /// Whether where the reader is has yet to be written down and `every`
    /// has gone by since a place last was. Never without one.
    fn is_due(&self, now: Instant, every: Option<Duration>) -> bool {
        let is_unwritten = self.at.is_some() && self.at != self.written;
        every.is_some_and(|every| {
            is_unwritten && (self.written_at).is_none_or(|at| now.duration_since(at) >= every)
        })
    }

    /// Notes where the reader is in `chapter`, the one open, as where it was
    /// left. One passed through within a frame was never followed, so there
    /// is nothing to note of it.
    pub fn leave(&mut self, chapter: usize) {
        if let Some(at) = self.at.filter(|at| at.chapter == chapter) {
            self.left.insert(at.chapter, at.offset);
        }
    }

    /// Which byte of `chapter` it was left at this session, unless it was
    /// read to its end.
    #[must_use]
    pub fn left_in(&self, chapter: usize) -> Option<usize> {
        self.left.get(&chapter).copied()
    }

    /// Keeps where the reader is, for [`back`](Self::back), before a jump
    /// takes them from it.
    pub fn jump(&mut self) {
        self.jumped_from.extend(self.at);
    }

    /// Where the last jump not gone back from was made, if any was: one made
    /// from where the reader is now is passed over, going nowhere.
    pub fn back(&mut self) -> Option<Place> {
        let at = self.at;
        std::iter::from_fn(|| self.jumped_from.pop()).find(|place| Some(*place) != at)
    }

    /// Forgets where `chapter` was left, it having been read to its end.
    pub fn finish(&mut self, chapter: usize) {
        self.left.remove(&chapter);
    }

    /// Deletes the bookmark of the book named `book`, and says whether
    /// there was one.
    pub fn forget(&self, book: u64) -> bool {
        self.file_of(book)
            .is_some_and(|file| files::remove(&file).is_ok())
    }

    fn file(&self) -> Option<PathBuf> {
        self.file_of(self.book?)
    }

    fn file_of(&self, book: u64) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join(named(book)))
    }
}

/// A book read before, as its bookmark remembers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    /// The file or page it was opened from.
    pub origin: PathBuf,
    /// What it is called.
    pub title: String,
    /// What the chapter it was left in is called, if anything.
    pub chapter: String,
    /// When it was last put down.
    pub read_at: SystemTime,
    /// Its bookmarks, which taking it off the list deletes: the one this was
    /// read from, then those of other texts it had under the same origin.
    pub files: Vec<PathBuf>,
}

impl Recent {
    /// Whether it was opened from `origin`, letter for letter: a path takes
    /// an address for the same with a slash after it, which is another page
    /// with a copy of its own.
    #[must_use]
    pub fn is_from(&self, origin: &Path) -> bool {
        self.origin.as_os_str() == origin.as_os_str()
    }
}

/// The books read before, as their bookmarks last said: read once, and
/// again only after a bookmark is written.
#[derive(Debug, Default, Resource)]
pub struct Shelf {
    books: Vec<Recent>,
    is_stale: bool,
}

impl Shelf {
    /// The books `bookmarks` keeps, each origin once and the one open first:
    /// putting a book down for another writes both in one frame, too close
    /// for their times to order them - and both may be of one origin, its
    /// file changed between, so the one open is told by its bookmark.
    #[must_use]
    pub fn scanned(bookmarks: &Bookmarks) -> Self {
        let mut books = bookmarks.dir().map(recent_books).unwrap_or_default();
        let open = bookmarks.file();
        if let Some(at) = (books.iter()).position(|book| book.files.first() == open.as_ref()) {
            books[..=at].rotate_right(1);
        }
        Self {
            books: one_per_origin(books),
            is_stale: false,
        }
    }

    /// The books, the one read last first.
    #[must_use]
    pub fn books(&self) -> &[Recent] {
        &self.books
    }

    /// Notes that a bookmark has been written since they were read.
    pub const fn mark_stale(&mut self) {
        self.is_stale = true;
    }

    /// Reads them again if a bookmark was written since, and says whether
    /// it did.
    pub fn refresh(&mut self, bookmarks: &Bookmarks) -> bool {
        if !self.is_stale {
            return false;
        }
        *self = Self::scanned(bookmarks);
        true
    }
}

/// `books` with each origin once, where the first of it stood, the bookmarks
/// of the rest on that row.
///
/// A bookmark is named by its book's text, so a file or page that changed
/// between readings has one for each text it had.
fn one_per_origin(books: Vec<Recent>) -> Vec<Recent> {
    let mut rows: Vec<Recent> = Vec::with_capacity(books.len());
    for book in books {
        match (rows.iter_mut()).find(|row| row.is_from(&book.origin)) {
            Some(row) => row.files.extend(book.files),
            None => rows.push(book),
        }
    }
    rows
}

/// Every book under `dir` whose bookmark says where it came from, the one
/// read last first; those of one instant by title, then by bookmark.
///
/// A bookmark written before bookmarks said that is passed over, there
/// being nothing to open it again by; it says so once its book is next
/// opened, which writes it again.
#[must_use]
pub fn recent_books(dir: &Path) -> Vec<Recent> {
    let mut found: Vec<Recent> = files::list(dir)
        .into_iter()
        // A bookmark's name has no extension: one cut short is a `.partial`.
        .filter(|path| path.extension().is_none())
        .filter_map(|path| {
            let written = files::modified(&path)?;
            let read = read_text(&path).ok()?;
            recent_in(&read, written, path)
        })
        .collect();
    found.sort_by(|one, other| {
        (other.read_at.cmp(&one.read_at))
            .then_with(|| one.title.cmp(&other.title))
            .then_with(|| one.files.cmp(&other.files))
    });
    found
}

/// What a bookmark says beyond the place: the lines [`Bookmarks::remember`]
/// writes after it.
fn recent_in(read: &str, read_at: SystemTime, file: PathBuf) -> Option<Recent> {
    let mut lines = read.lines().skip(1);
    let origin = PathBuf::from(lines.next().filter(|origin| !origin.is_empty())?);
    let title = lines.next().unwrap_or_default().to_owned();
    let chapter = lines.next().unwrap_or_default().to_owned();
    Some(Recent {
        origin,
        title,
        chapter,
        read_at,
        files: vec![file],
    })
}

/// How often a place that changed is written down as it is read: in a page
/// of a browser, whose tab may be closed without a word.
const WRITTEN_EVERY: Option<Duration> = if IN_A_PAGE {
    Some(Duration::from_secs(2))
} else {
    None
};

/// Follows where the reader is, writing it down whenever they leave a
/// chapter or the reader itself, and in a page as they read.
///
/// Written on those two rather than every keypress: a bookmark is only read
/// once a session, so writing one per word would be a file write a frame
/// for a value nothing looks at until next time. Where the reader is now is
/// still kept, for [`Bookmarks::put_down`].
///
/// While the voice reads, the reader is where it has got to: the focus
/// stays where the reading was started from.
pub fn remember_place(
    (mut bookmarks, mut shelf): (ResMut<Bookmarks>, ResMut<Shelf>),
    opened: Res<Opened>,
    focused: Focused,
    transport: Res<Transport>,
    mut leaving: MessageReader<bevy_app::AppExit>,
) {
    let is_leaving = leaving.read().count() > 0;
    let has_moved = opened.is_changed() || focused.is_changed() || transport.is_changed();
    let now = Instant::now();
    if !has_moved && !is_leaving && !bookmarks.is_due(now, WRITTEN_EVERY) {
        return;
    }
    let sounding = transport
        .sounding_from()
        .and_then(|sentence| focused.reading().sentence_span(sentence));
    let place = Place {
        chapter: opened.index(),
        offset: sounding
            .or_else(|| focused.span())
            .map_or(0, |span| span.start),
    };
    if bookmarks.at != Some(place) {
        bookmarks.at = Some(place);
    }
    // A newly inserted resource counts as changed, so the first frame of
    // every session would otherwise write back the place it just read.
    let is_put_down = opened.is_changed() || is_leaving;
    let is_due = is_put_down || bookmarks.is_due(now, WRITTEN_EVERY);
    if !is_due || bookmarks.written == Some(place) {
        return;
    }
    bookmarks.written = Some(place);
    bookmarks.written_at = Some(now);
    if bookmarks.remember(place, &opened) {
        shelf.mark_stale();
    }
}

#[cfg(test)]
mod tests;

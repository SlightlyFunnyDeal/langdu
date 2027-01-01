//! Opening a web page's article from inside the reader.
//!
//! The command names the page and a thread fetches it, the way an export is
//! written: a fetch takes seconds, and the frame loop waits on nothing.

mod page;
#[cfg(test)]
mod tests;

pub use page::{Fallback, PageFetch};

use crate::common::command::{Args, Outcome};
use crate::reader::Book;
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};
use rust_i18n::t;

use crate::ui::chrome::news::NewsReach;
use crate::ui::chrome::open::Opening;
use crate::ui::queue::tasks::{Heard, TaskStatus};
use crate::ui::settings::Preferences;

use crate::client::article::is_url;
use crate::client::files;
use crate::client::open::{PageSource, page_named};
use crate::common::naming::book_name;
use crate::ui::chrome::toast::{Kind, Toasts};

/// What a second fetch is refused with while one is running.
pub fn already() -> String {
    t!("fetch.already").into_owned()
}

/// What a line naming no page is refused with.
pub fn not_a_url() -> String {
    t!("fetch.not-a-url").into_owned()
}

/// What an opened page is announced with.
fn opened(title: &str) -> String {
    t!("fetch.opened", title = title).into_owned()
}

/// What a page that would not open is reported with.
fn failed(reason: &str) -> String {
    t!("fetch.failed", reason = reason).into_owned()
}

/// What a page read from the text its feed carried is announced with.
fn from_feed(title: &str, reason: &str) -> String {
    t!("fetch.from-feed", title = title, reason = reason).into_owned()
}

/// What a fetch whose thread ended without a word is reported as.
pub(crate) fn interrupted() -> String {
    t!("fetch.interrupted").into_owned()
}

/// A page being fetched to be opened, until its thread is heard from or
/// it is cancelled, which lets the thread go: what it sends then is sent to
/// nobody.
#[derive(Resource)]
pub struct Fetching {
    page: PageFetch,
    /// The book the page was, where it is being fetched again in place of
    /// its copy, which says whether it changed.
    was: Option<Book>,
}

/// Whether a book is on its way to be opened: the page in `fetching`, or one
/// a browser keeps.
pub fn is_book_coming(fetching: Option<&Fetching>) -> bool {
    fetching.is_some() || files::is_awaiting_book()
}

#[cfg(test)]
impl Fetching {
    /// A fetch of `url` standing in flight and listed in `tasks`, answered
    /// by whatever the returned end sends, which is what the thread would
    /// have done.
    pub fn standing(
        url: &str,
        tasks: &mut crate::ui::queue::tasks::Tasks,
    ) -> (Self, std::sync::mpsc::Sender<Result<Book, String>>) {
        let (page, says) = PageFetch::standing(url, tasks);
        (Self { page, was: None }, says)
    }

    /// The same fetch, of a page that was the book `was` and is fetched
    /// again in place of its copy.
    pub fn refreshing(self, was: Book) -> Self {
        Self {
            was: Some(was),
            ..self
        }
    }

    /// The same fetch, reading `fallback` should the page not be readable.
    pub fn with_fallback(self, fallback: Fallback) -> Self {
        Self {
            page: self.page.with_fallback(fallback),
            ..self
        }
    }
}

/// What starting a fetch reaches.
#[derive(SystemParam)]
pub struct Starting<'w, 's> {
    running: Option<Res<'w, Fetching>>,
    opening: Opening<'w, 's>,
    reach: Res<'w, NewsReach>,
    preferences: Res<'w, Preferences>,
    pub(crate) toasts: ResMut<'w, Toasts>,
}

impl Starting<'_, '_> {
    /// The book being read.
    pub fn book(&self) -> &Book {
        self.opening.library().book()
    }

    /// Opens the page at `url` - its kept copy at once where there is one,
    /// else by fetching it, reading `fallback` should it not be readable -
    /// and closes the box the address may have been named in.
    pub fn start(&mut self, url: &str, fallback: Option<Fallback>) -> Outcome {
        if self.running.is_some() {
            return Outcome::refused(already());
        }
        if !is_url(url) {
            return Outcome::refused(not_a_url());
        }
        if let Some(copy) = self.opening.library().copies().open(url) {
            match copy {
                Ok(book) => {
                    self.toasts.say(opened(&book.title));
                    self.opening.open(book, Some(url.into()));
                    return Outcome::Done;
                }
                Err(why) => self.toasts.warn(why),
            }
        }
        self.fetch(url.to_owned(), fallback, None)
    }

    /// Fetches the open article again, in place of the copy it was opened
    /// from; one that does not read leaves the copy as it was.
    pub fn refresh(&mut self) -> Outcome {
        let library = self.opening.library();
        let Some(url) = library.origin().and_then(page_named).map(str::to_owned) else {
            return Outcome::refused(t!("fetch.not-an-article"));
        };
        if self.running.is_some() {
            return Outcome::refused(already());
        }
        let was = library.book().clone();
        self.fetch(url, None, Some(was))
    }

    /// Starts a thread fetching the page at `url`, which keeps the page it
    /// read: the fetch is a row on the jobs from here.
    fn fetch(&mut self, url: String, fallback: Option<Fallback>, was: Option<Book>) -> Outcome {
        let source = PageSource {
            web: self.reach.web().clone(),
            kept: self.opening.library().copies().as_kept().cloned(),
            has_pictures: self.preferences.settings().pictures,
        };
        match PageFetch::start(url, fallback, source, self.opening.tasks_mut()) {
            Ok(page) => {
                self.opening.begin_fetch(Fetching { page, was });
                Outcome::Done
            }
            Err(why) => Outcome::refused(why),
        }
    }
}

/// What opening `book`, the page fetched, is announced with: where it was
/// fetched again in place of its copy, whether that changed it.
fn said_on_opening(was: Option<&Book>, book: &Book) -> String {
    match was {
        None => opened(&book.title),
        Some(was) if is_changed(was, book) => {
            t!("fetch.refreshed-changed", title = book.title).into_owned()
        }
        Some(_) => t!("fetch.refreshed", title = book.title).into_owned(),
    }
}

/// Whether `book` reads otherwise than it `was`. Its whole text is compared,
/// where a book's name is made of each chapter's start and length.
fn is_changed(was: &Book, book: &Book) -> bool {
    let was_read = was.chapters.iter().map(|chapter| &chapter.text);
    let is_read = book.chapters.iter().map(|chapter| &chapter.text);
    was.title != book.title || was_read.ne(is_read)
}

/// Starts fetching the page the line names.
pub fn open_url(In(args): In<Args>, mut starting: Starting) -> Outcome {
    starting.start(args.positional(0).unwrap_or_default(), None)
}

/// Fetches the open article again, in place of its copy.
pub fn refresh_article(_: In<Args>, mut starting: Starting) -> Outcome {
    starting.refresh()
}

/// Opens the fetched page in place of the book being read, or says why it
/// did not open, once its thread has answered; a cancelled fetch is let
/// go of instead, and opens nothing.
pub fn settle_fetch(
    running: Option<Res<Fetching>>,
    mut opening: Opening,
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) {
    let Some(running) = running else {
        return;
    };
    let fetched = match running.page.heard(opening.tasks()) {
        Heard::Waiting => return,
        Heard::Cancelled => {
            commands.remove_resource::<Fetching>();
            return;
        }
        Heard::Answered(fetched) => fetched.map_err(Some),
        Heard::Lost => Err(None),
    };
    let url = &running.page.url;
    let (kind, said, ended) = match fetched {
        Ok(book) => {
            let was = running.was.as_ref();
            let said = said_on_opening(was, &book);
            // The page's old text is gone, and with it the place kept in it.
            let replaced = was.map(book_name).filter(|was| *was != book_name(&book));
            opening.open(book, Some(url.into()));
            if let Some(was) = replaced {
                opening.library_mut().forget(was);
            }
            (Kind::Info, said, TaskStatus::Done)
        }
        Err(why) => match running.page.fed(opening.library().copies(), why) {
            Ok((book, reason)) => {
                let said = from_feed(&book.title, &reason);
                opening.open(book, Some(url.into()));
                (Kind::Warning, said, TaskStatus::Done)
            }
            Err(why) => (
                Kind::Warning,
                why.map_or_else(interrupted, |why| failed(&why)),
                TaskStatus::Failed,
            ),
        },
    };
    // After the opening, so it ends over the book it opened and is still
    // listed as having done so.
    opening.tasks_mut().end(running.page.task(), ended);
    toasts.tell(kind, said);
    commands.remove_resource::<Fetching>();
}

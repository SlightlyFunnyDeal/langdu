//! The ways a book is brought in, an overlay and a key each: a file
//! chosen in the picker, a page named by its address, a pasted text, or a
//! book read before.

mod parts;
mod picker;
mod recent;

pub mod clipboard;

#[cfg(test)]
mod tests;

use crate::common::command::{Args, Outcome, book};
use std::path::{Path, PathBuf};

use crate::client::files;
use crate::client::open::{load_book, page_named};
use crate::reader::Book;
use bevy_app::{App, Update};
use bevy_ecs::prelude::{
    ChildOf, Commands, Component, Entity, IntoScheduleConfigs, Query, Res, ResMut, Resource, With,
    run_once,
};
use bevy_ecs::system::{In, SystemParam};

use crate::ui::book::import::Narration;
use crate::ui::book::library::Library;
use crate::ui::book::opened::Opened;
use crate::ui::book::position::{Bookmarks, Shelf};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::keys::take_keys;
use crate::ui::chrome::overlay::CloseOverlay;
use crate::ui::chrome::settings::SettingsRoot;
use crate::ui::chrome::theme::wear_theme;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::Tasks;

pub use parts::{open_file_box, open_page_box, open_paste_box};
#[cfg(test)]
pub use recent::RecentRow;
pub use recent::{open_recent_box, remove_recent};

/// The file picker's root.
#[derive(Component, Debug, Default)]
pub struct OpenOverlay;

/// The root of the box a page's address is typed into.
#[derive(Component, Debug, Default)]
pub struct PageOverlay;

/// The paste box's root.
#[derive(Component, Debug, Default)]
pub struct PasteOverlay;

/// The root of the list of books read before.
#[derive(Component, Debug, Default)]
pub struct RecentOverlay;

/// Marks the box of a way in, inside its overlay's root: what a book
/// opened or a page asked for closes.
#[derive(Component, Debug)]
pub struct WayIn;

/// The box a text is pasted into.
#[derive(Component, Debug)]
pub struct PasteEditor;

/// The field a page's address is typed into.
#[derive(Component, Debug)]
pub struct PageField;

/// What the paste box holds and has not yet been read: kept while the
/// overlay is closed, so a text part way through being pasted is there
/// to come back to.
#[derive(Resource, Debug, Default)]
pub struct OpenDraft(String);

/// The paste kept while its box is closed.
pub fn add_open(app: &mut App) {
    app.init_resource::<OpenDraft>();
}

/// Opens a way in over the welcome at the start of a session given no
/// book: in the first `Update` rather than at start, so its parts are
/// dressed in the theme the settings name rather than the default one,
/// and before its part is given the keyboard.
pub fn add_open_at_start(app: &mut App) {
    app.add_systems(
        Update,
        open_at_start
            .run_if(run_once)
            .after(wear_theme)
            .before(take_keys),
    );
}

/// Fetches the page at `url` and opens it, the way `url-open` does.
pub fn open_url(registry: &Registry, commands: &mut Commands, url: &str) {
    registry.run_line(commands, &format!("{} {url}", book::URL_OPEN.name));
}

/// Opens the books read before over the welcome where the session was
/// started with no book, or where none has been read a page's first text,
/// or else the picker: there is nothing else to do until one is opened.
fn open_at_start(
    opened: Res<Opened>,
    (mut shelf, bookmarks): (ResMut<Shelf>, Res<Bookmarks>),
    registry: Res<Registry>,
    mut commands: Commands,
) {
    if opened.chapter().is_some() {
        return;
    }
    shelf.refresh(&bookmarks);
    if !shelf.books().is_empty() {
        registry.run_line(&mut commands, RECENT_OPEN);
    } else if !files::open_first_text() {
        registry.run_line(&mut commands, BOOK_OPEN);
    }
}

/// The commands a session given no book starts on.
const BOOK_OPEN: &str = book::BOOK_OPEN.name;
const RECENT_OPEN: &str = book::RECENT_OPEN.name;

/// Reads what the paste box holds, replacing the book being read; with
/// the box closed its key does nothing.
pub fn load_import(
    _: In<Args>,
    (mut opening, pasting): (Opening, Query<(), With<PasteOverlay>>),
    mut draft: ResMut<OpenDraft>,
) -> Outcome {
    if pasting.is_empty() {
        return Outcome::Done;
    }
    opening.open_paste(std::mem::take(&mut draft.0));
    Outcome::Done
}

/// The most of a paste's first line its title takes.
const PASTE_TITLE_CHARS: usize = 40;

/// What a pasted text is called: its first line that says anything, cut
/// short, so the books read before and the frame can name it - a tab or a
/// carriage return in it a space, as a kept copy writes a title.
fn paste_title(text: &str) -> String {
    let first = text.lines().map(str::trim).find(|line| !line.is_empty());
    first
        .unwrap_or_default()
        .chars()
        .map(|c| if matches!(c, '\t' | '\r') { ' ' } else { c })
        .take(PASTE_TITLE_CHARS)
        .collect()
}

/// What opening a book reaches: the book held, the way in it was chosen
/// by and the settings it was chosen over, the tasks listed beside
/// it, and the file its own audio is read from.
#[derive(SystemParam)]
pub struct Opening<'w, 's> {
    library: Library<'w>,
    ways: Query<'w, 's, &'static ChildOf, With<WayIn>>,
    over: Query<'w, 's, Entity, With<SettingsRoot>>,
    tasks: ResMut<'w, Tasks>,
    narration: ResMut<'w, Narration>,
    commands: Commands<'w, 's>,
}

impl<'w> Opening<'w, '_> {
    /// Opens `book`, read from `origin`, and goes to its page, no longer
    /// listing the tasks that have ended.
    pub fn open(&mut self, book: Book, origin: Option<PathBuf>) {
        self.library.open_book(book, origin);
        self.tasks.next_book();
        self.narration.from = None;
        self.close_ways();
        for standing in &self.over {
            self.commands.trigger(CloseOverlay { entity: standing });
        }
    }

    /// Opens a pasted `text` as a book of one chapter titled by its first
    /// line, kept so it can be opened again.
    pub fn open_paste(&mut self, text: String) {
        let book = crate::common::text::as_book(paste_title(&text), text);
        let origin = self.library.copies().keep_paste(&book);
        self.open(book, origin);
    }

    /// The book held, and where it came from.
    pub const fn library(&self) -> &Library<'w> {
        &self.library
    }

    /// The same, to change.
    pub const fn library_mut(&mut self) -> &mut Library<'w> {
        &mut self.library
    }

    /// Closes the box a book is being chosen in, if one stands.
    pub fn close_ways(&mut self) {
        for way in &self.ways {
            self.commands.trigger(CloseOverlay {
                entity: way.parent(),
            });
        }
    }

    /// Stands `fetching`, a fetch under way, and closes the box its address
    /// may have been named in.
    pub fn begin_fetch(&mut self, fetching: impl Resource) {
        self.commands.insert_resource(fetching);
        self.close_ways();
    }

    /// The tasks listed, read without marking them changed.
    pub fn tasks(&self) -> &Tasks {
        &self.tasks
    }

    /// The tasks listed, for one that opened the book to end over it.
    pub fn tasks_mut(&mut self) -> &mut Tasks {
        &mut self.tasks
    }

    /// Opens again the book opened before from `origin`: a page by its copy
    /// or by fetching it, a file or a kept copy by its path. Says whether it
    /// is open or, for a page, asked for.
    pub fn open_origin(&mut self, registry: &Registry, origin: &Path, toasts: &mut Toasts) -> bool {
        let Some(url) = page_named(origin) else {
            return self.open_file(origin, toasts);
        };
        open_url(registry, &mut self.commands, url);
        true
    }

    /// Opens the book at `path` and goes to it, or says why it did not
    /// open, leaving what was being read; answers whether it did. An EPUB
    /// has what it carries of its own read in, the way a book opened at the
    /// start does.
    pub fn open_file(&mut self, path: &Path, toasts: &mut Toasts) -> bool {
        if files::asked_for(path) {
            self.close_ways();
            return true;
        }
        // A page is not opened here, so no picture is to be fetched.
        match load_book(path, self.library.copies().as_kept(), false) {
            Ok(loaded) => {
                let origin = files::absolute(path);
                self.open(loaded.book, Some(origin.clone()));
                if loaded.is_epub {
                    self.narration.from = Some(origin);
                }
                true
            }
            Err(why) => {
                toasts.warn(why);
                false
            }
        }
    }
}

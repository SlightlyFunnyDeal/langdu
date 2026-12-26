//! The words a reader saved, and the key that saves the one in focus.
//!
//! Every change is made to the file at once, since a word saved and lost
//! to a crash is one the reader believes they still have.

use std::path::PathBuf;
use web_time::{SystemTime, UNIX_EPOCH};

use crate::client::words::rewrite;
use crate::common::command::{Args, Outcome};
use crate::common::saved::{SavedWord, Words};
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};
use rust_i18n::t;

use crate::ui::book::opened::Opened;
use crate::ui::book::position::Bookmarks;
use crate::ui::chrome::toast::Toasts;
use crate::ui::reading::navigate::Focused;

/// What a card's title opens with while its word is saved.
pub const SAVED_MARK: &str = "★";

/// The saved words, and the file they are kept in between sessions.
#[derive(Debug, Default, Resource)]
pub struct Saved {
    words: Words,
    /// Nowhere, for a session that keeps nothing.
    file: Option<PathBuf>,
}

impl Saved {
    /// The words `file` held when the session started, kept there from
    /// here on.
    #[must_use]
    pub const fn kept_in(words: Words, file: Option<PathBuf>) -> Self {
        Self { words, file }
    }

    /// The list as it stands.
    #[must_use]
    pub const fn words(&self) -> &Words {
        &self.words
    }

    /// Saves `saved` or takes its word off, and says whether it is now
    /// saved.
    ///
    /// # Errors
    ///
    /// The file could not be read or written; the list is as it was.
    pub fn toggle(&mut self, saved: SavedWord) -> Result<bool, String> {
        self.change(|words| words.toggle(saved))
    }

    /// Takes `word` off the list.
    ///
    /// # Errors
    ///
    /// As [`Self::toggle`].
    pub fn remove(&mut self, word: &str) -> Result<(), String> {
        self.change(|words| words.remove(word)).map(drop)
    }

    /// Makes `change` to the list its file holds now, which another reader
    /// open beside this one may have added to, and takes that as the list.
    fn change<T>(&mut self, change: impl FnOnce(&mut Words) -> T) -> Result<T, String> {
        let Some(file) = &self.file else {
            return Ok(change(&mut self.words));
        };
        let (words, changed) = rewrite(file, change)
            .map_err(|why| t!("words.not-kept", path = file.display(), why = why).into_owned())?;
        self.words = words;
        Ok(changed)
    }
}

/// Adds to `saved` the words of the file called `name` with `bytes` in it, if
/// that is a list or an export of one, and says how many were not there yet;
/// answers whether it was.
#[cfg(any(target_arch = "wasm32", test))]
pub fn take_in(
    name: &std::path::Path,
    bytes: &[u8],
    saved: &mut Saved,
    toasts: &mut Toasts,
) -> bool {
    let Some(others) = crate::client::words::archive::list_in(name, bytes) else {
        return false;
    };
    let of = others.saved().len();
    match saved.change(|words| words.take_in(others)) {
        Ok(added) => toasts.say(t!("words.taken-in", added = added, of = of)),
        Err(why) => toasts.warn(why),
    }
    true
}

/// What saving a word reaches: the word, where it is, and the list.
#[derive(SystemParam)]
pub struct Saving<'w> {
    focused: Focused<'w>,
    opened: Res<'w, Opened>,
    bookmarks: Res<'w, Bookmarks>,
    saved: ResMut<'w, Saved>,
    toasts: ResMut<'w, Toasts>,
}

impl Saving<'_> {
    /// The word in focus as the list keeps it: with its sentence, and
    /// where the book and the chapter put it.
    fn met(&self) -> Option<SavedWord> {
        let span = self.focused.span()?;
        let reading = self.focused.reading();
        let sentence = reading.sentence_span(self.focused.sentence_index()?)?;
        let origin = self.bookmarks.origin();
        Some(SavedWord {
            word: reading.word(&span).to_owned(),
            sentence: reading.word(&sentence).to_owned(),
            book: self.opened.title().to_owned(),
            chapter: self.opened.chapter_name().to_owned(),
            origin: origin
                .map(|origin| origin.display().to_string())
                .unwrap_or_default(),
            chapter_index: self.opened.index(),
            offset: span.start,
            saved_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs()),
        })
    }
}

/// Saves the word in focus, or takes it off the list where it is saved
/// already.
pub fn save_word(_: In<Args>, mut saving: Saving) -> Outcome {
    let Some(met) = saving.met() else {
        return Outcome::refused(t!("words.no-word"));
    };
    let word = met.word.clone();
    match saving.saved.toggle(met) {
        Ok(true) => saving.toasts.say(t!("words.saved", word = word)),
        Ok(false) => saving.toasts.say(t!("words.unsaved", word = word)),
        Err(why) => saving.toasts.warn(why),
    }
    Outcome::Done
}

#[cfg(test)]
mod tests;

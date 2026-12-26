//! Opening a saved word's book at the word: another book by the file or page
//! it came from, then landing on the word once its book is open.

use std::path::PathBuf;

use crate::client::files;
use crate::common::command::{Args, Outcome};
use bevy_ecs::prelude::{Commands, Query, Res, ResMut, Resource, With};
use bevy_ecs::system::{In, SystemParam};
use rust_i18n::t;

use super::{WordsList, WordsRoot, word_at};
use crate::ui::book::fetch::Fetching;
use crate::ui::book::library::Library;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::open::Opening;
use crate::ui::chrome::overlay::{Pick, Standing};
use crate::ui::chrome::toast::Toasts;
use crate::ui::reading::saved::Saved;

/// A saved word's place, landed on once the book from `origin` is open.
#[derive(Resource, Debug)]
pub struct WordPlace {
    pub(super) origin: PathBuf,
    pub(super) chapter: usize,
    pub(super) offset: usize,
}

/// What opening a saved word reaches.
#[derive(SystemParam)]
pub struct WordOpening<'w, 's> {
    saved: Res<'w, Saved>,
    lists: Query<'w, 's, &'static Pick, With<WordsList>>,
    opening: Opening<'w, 's>,
    standing: Standing<'w, 's, WordsRoot>,
    registry: Res<'w, Registry>,
    toasts: ResMut<'w, Toasts>,
}

/// Opens the book the word in hand was saved from, at the word; one saved
/// from a text nothing kept is refused, and the list stays where a file
/// will not open.
pub fn open_word(_: In<Args>, mut asked: WordOpening, mut commands: Commands) -> Outcome {
    let Some(pick) = asked.lists.iter().next() else {
        return Outcome::Done;
    };
    let Some(word) = word_at(asked.saved.words().saved(), pick.at()) else {
        return Outcome::Done;
    };
    if word.origin.is_empty() {
        return Outcome::refused(t!("words.nowhere", word = word.word));
    }
    let origin = PathBuf::from(&word.origin);
    let (chapter, offset) = (word.chapter_index, word.offset);
    if asked.opening.library().origin() == Some(origin.as_path()) {
        asked.opening.library_mut().open_place(chapter, offset);
    } else {
        let opening = &mut asked.opening;
        if !opening.open_origin(&asked.registry, &origin, &mut asked.toasts) {
            // It has said why.
            return Outcome::Done;
        }
        commands.insert_resource(WordPlace {
            origin,
            chapter,
            offset,
        });
    }
    asked.standing.close(&mut commands);
    Outcome::Done
}

/// Lands on a saved word once its book is open, waiting while a page is
/// fetched; a place nothing is coming for is let go of. It is no jump within
/// that book: going back is to the one the reader was in.
pub fn land_on_word(
    place: Option<Res<WordPlace>>,
    fetching: Option<Res<Fetching>>,
    mut library: Library,
    mut commands: Commands,
) {
    let Some(place) = place else {
        return;
    };
    if library.origin() == Some(place.origin.as_path()) {
        library.enter(place.chapter, place.offset);
    } else if fetching.is_some() || files::is_awaiting_book() {
        return;
    }
    commands.remove_resource::<WordPlace>();
}

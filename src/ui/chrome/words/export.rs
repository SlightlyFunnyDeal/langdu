//! The saved words as a file Anki imports, written from the list or the
//! palette.

use std::path::PathBuf;

use crate::client::cache::Sourced;
use crate::client::files;
use crate::client::shelf::names;
use crate::client::words::{EXPORT_NAME, export};
use crate::common::command::{Args, Outcome};
use crate::common::saved::SavedWord;
use crate::common::saved::anki::Card;
use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::system::{In, SystemParam};
use rust_i18n::t;

use crate::ui::chrome::toast::Toasts;
use crate::ui::reading::saved::Saved;
use crate::ui::reading::state::Reading;
use crate::ui::settings::Preferences;
use crate::ui::voice::cache::{ClipCache, TranslationCache};

/// What an export reads: the words, what they mean, and what was spoken
/// and translated of their sentences.
#[derive(SystemParam)]
pub struct Exporting<'w> {
    saved: Res<'w, Saved>,
    reading: Res<'w, Reading>,
    preferences: Res<'w, Preferences>,
    clips: Res<'w, ClipCache>,
    translations: Res<'w, TranslationCache>,
    toasts: ResMut<'w, Toasts>,
}

impl Exporting<'_> {
    /// One word as Anki's note of it, apart from the audio a copy names:
    /// what the dictionary `order` puts first says, and the sentence's
    /// English where it was translated.
    fn card(&self, word: &SavedWord, order: &[&str]) -> Card {
        let reader = self.reading.reader();
        let found = reader.look_up(&word.word, order);
        let reading = reader.reading(&word.word, order).unwrap_or_default();
        let english = self.translations.locate(&word.sentence);
        Card {
            english: english.and_then(Sourced::open).unwrap_or_default(),
            ..Card::of(word, reading, found.first())
        }
    }
}

/// Writes the saved words as a file Anki imports, to the path given or
/// the directory the reader was started in, the audio of each sentence
/// the voice in use has spoken in a folder beside it.
pub fn export_words(In(args): In<Args>, mut exporting: Exporting) -> Outcome {
    let saved = exporting.saved.words().saved();
    if saved.is_empty() {
        return Outcome::refused(t!("words.none"));
    }
    let to = PathBuf::from(args.positional(0).unwrap_or(EXPORT_NAME));
    let order = names(&exporting.preferences.settings().dictionaries);
    // shortcut: reads a translation and copies a clip per word on the frame
    // thread, about a tenth of a second a thousand words from a warm disk;
    // move it to a thread as the book export is if that stalls a reader.
    let cards = saved
        .iter()
        .map(|word| {
            let card = exporting.card(word, &order);
            (card, exporting.clips.locate(&word.sentence))
        })
        .collect();
    let exported = match export(cards, exporting.saved.words(), &to) {
        Ok(exported) => exported,
        Err(why) => {
            let path = to.display();
            return Outcome::refused(t!("words.not-exported", path = path, why = why));
        }
    };
    let whole = files::absolute(&exported.to);
    let (count, path) = (saved.len(), whole.display());
    exporting
        .toasts
        .say(t!("words.exported", count = count, path = path));
    let audio = if let Some(media) = &exported.media {
        t!(
            "words.exported-audio",
            audio = exported.with_audio,
            count = count,
            folder = media.file_name().unwrap_or_default().to_string_lossy()
        )
    } else {
        t!("words.exported-no-audio")
    };
    exporting.toasts.say(audio);
    Outcome::Done
}

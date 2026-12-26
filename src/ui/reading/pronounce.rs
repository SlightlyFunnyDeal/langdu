//! The word on the card, heard: audio-cmn's recording of it, or the
//! syllables it is read in, played as a preview at the pace it was said.

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{FromWorld, Query, Res, ResMut, Resource, With, World};
use bevy_ecs::system::In;
use rust_i18n::t;

use crate::client::fetch::Fetchable;
use crate::client::files;
use crate::client::paths::{DEFAULT_RECORDINGS, in_data};
use crate::client::recordings::Recordings;
use crate::common::command::{Args, Outcome};
use crate::ui::book::pieces::WantPiece;
use crate::ui::reading::navigate::Focused;
use crate::ui::reading::popup::Popup;
use crate::ui::settings::Preferences;
use crate::ui::voice::playback::Player;
use crate::ui::voice::transport::Voice;

/// A recording is speech as it was said, so it plays at its own pace
/// rather than the one set for the voice.
const OWN_PACE: f32 = 1.0;

/// Where the recordings are packed, and the pack once a press opened it.
#[derive(Resource)]
pub struct Pronouncing {
    path: PathBuf,
    recordings: Option<Recordings>,
}

/// The pack the settings name.
impl FromWorld for Pronouncing {
    fn from_world(world: &mut World) -> Self {
        Self::at(
            world
                .resource::<Preferences>()
                .settings()
                .recordings
                .clone(),
        )
    }
}

impl Pronouncing {
    /// The recordings packed at `path`, opened on the first press.
    #[must_use]
    pub const fn at(path: PathBuf) -> Self {
        Self {
            path,
            recordings: None,
        }
    }

    /// Whether the pack is not there, and is where a fetch would leave it.
    fn would_be_fetched(&self) -> bool {
        self.recordings.is_none()
            && self.path == in_data(DEFAULT_RECORDINGS)
            && !files::exists(&self.path)
    }

    /// The pack, opened if it is not yet.
    fn recordings(&mut self) -> Result<&mut Recordings, String> {
        let recordings = match self.recordings.take() {
            Some(recordings) => recordings,
            None => Recordings::open(&self.path)?,
        };
        Ok(self.recordings.insert(recordings))
    }
}

/// Plays the open card's word in place of the reading, which it pauses:
/// the word's recording, or its syllables. Says why when the pack holds
/// neither or will not open, and offers the pack where there is none yet.
pub fn speak_word(
    _: In<Args>,
    (focused, popups): (Focused, Query<(), With<Popup>>),
    mut voice: Voice,
    player: Res<Player>,
    (mut pronouncing, mut wants): (ResMut<Pronouncing>, MessageWriter<WantPiece>),
) -> Outcome {
    let Some(word) = focused.word().filter(|_| !popups.is_empty()) else {
        return Outcome::Done;
    };
    if pronouncing.would_be_fetched() {
        wants.write(WantPiece::of(Fetchable::Recordings));
        return Outcome::Done;
    }
    let recordings = match pronouncing.recordings() {
        Ok(recordings) => recordings,
        Err(why) => {
            let command = Fetchable::Recordings.fetch_line();
            return Outcome::refused(t!(
                "popup.recordings-missing",
                error = why,
                command = command
            ));
        }
    };
    let reader = focused.reading().reader();
    let Some(clip) = recordings.said(word, &reader.simplified(word), reader.pinyin(word)) else {
        return Outcome::refused(t!("popup.unrecorded", word = word));
    };
    voice.pause();
    // The preview takes the sink, so the sentence is fed again on carrying
    // on rather than resumed inside the word.
    voice.restart();
    player.preview(clip, OWN_PACE);
    Outcome::Done
}

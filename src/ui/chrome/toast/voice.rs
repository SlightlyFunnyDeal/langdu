//! What the voice is doing, said as a toast where it is news: loading,
//! missing, arriving or broken. Ready, speaking and paused say nothing,
//! since the play button shows them. Loading is news for a moment, the
//! head's badge standing for it after, and a missing voice a warning for as
//! long as any other, since it would cover the text of a reader who wants
//! none; the rest stay until the voice moves on or a click puts them away.
//!
//! One toast at a time, said once as the voice comes to each state and
//! ended as it leaves it: a toast clicked away is not said again until the
//! voice moves on, and a download's toast has its words changed as it goes.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Local, Res, ResMut};
use bevy_ecs::system::SystemParam;
use rust_i18n::t;

use crate::client::fetch::Fetchable;
use crate::common::command::other;
use crate::ui::book::pieces::{Pieces, Underway, called};
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::toast::{Kind, TOAST_WINDOW, Toasts, Told};
use crate::ui::reading::welcome::Equipment;
use crate::ui::text::byte_size;
use crate::ui::voice::speech::{Speech, VoiceState};

/// Which of the voice's states the reader was last told of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Heard {
    /// Nothing worth a toast.
    #[default]
    Quiet,
    /// Its weights being read, which is said and then left to the head's
    /// badge: a toast standing that long would cover the page's corner.
    Loading,
    /// Not there, and a download would bring it.
    Missing(Fetchable),
    /// Its download under way.
    Arriving(Fetchable),
    /// Broken, for this reason.
    Failed(String),
}

/// What the voice's toasts are said from.
#[derive(SystemParam)]
pub struct Voice<'w> {
    speech: Res<'w, Speech>,
    equipment: Res<'w, Equipment>,
    pieces: Res<'w, Pieces>,
    keys: Res<'w, Keys>,
}

impl Voice<'_> {
    fn is_changed(&self) -> bool {
        self.speech.is_changed() || self.equipment.is_changed() || self.pieces.is_changed()
    }

    fn heard(&self) -> Heard {
        match self.speech.state() {
            VoiceState::Loading => Heard::Loading,
            VoiceState::Ready => Heard::Quiet,
            VoiceState::Failed(message) => match self.equipment.voice.lacking() {
                Some(what) if self.pieces.underway(what).is_some() => Heard::Arriving(what),
                Some(what) => Heard::Missing(what),
                None => Heard::Failed(message.clone()),
            },
        }
    }

    /// How far the download of `what` has got, in words.
    fn arriving(&self, what: Fetchable) -> String {
        let progress = self.pieces.underway(what).map(Underway::label);
        t!(
            "welcome.arriving",
            name = called(what),
            progress = progress.unwrap_or_default()
        )
        .into_owned()
    }

    /// Says `heard`, answering with what holds it on screen.
    fn say(&self, heard: &Heard, toasts: &mut Toasts) -> Option<Told> {
        match heard {
            Heard::Quiet => None,
            Heard::Loading => Some(toasts.say_for(t!("voice.loading"), TOAST_WINDOW)),
            Heard::Arriving(what) => Some(toasts.stay(Kind::Info, self.arriving(*what))),
            Heard::Failed(message) => {
                Some(toasts.stay(Kind::Error, t!("voice.failed", message = message)))
            }
            Heard::Missing(what) => {
                let size = byte_size(self.pieces.bytes_missing(*what));
                let kind = Kind::Warning;
                let told = toasts.stand(kind, t!("voice.missing").into_owned(), kind.window());
                let fetch = self.keys.0.binding_for(other::FETCH.name);
                if let Some(&fetch) = fetch {
                    let label = t!("welcome.download", name = called(*what), size = size);
                    toasts.offer(told, fetch, label);
                }
                Some(told)
            }
        }
    }
}

/// What the reader was last told of the voice, and the toast saying it.
#[derive(Debug, Default)]
pub struct LastTold {
    heard: Heard,
    told: Option<Told>,
}

/// Says what the voice has come to, once, ending what was said of where it
/// was; a download's toast follows its progress.
pub fn tell_voice(voice: Voice, mut toasts: ResMut<Toasts>, mut last: Local<LastTold>) {
    if !voice.is_changed() {
        return;
    }
    let heard = voice.heard();
    if heard == last.heard {
        if let (Heard::Arriving(what), Some(told)) = (&heard, last.told) {
            toasts.update(told, voice.arriving(*what));
        }
        return;
    }
    if let Some(told) = last.told.take() {
        toasts.end(told);
    }
    last.told = voice.say(&heard, &mut toasts);
    last.heard = heard;
}

#[cfg(test)]
mod tests;

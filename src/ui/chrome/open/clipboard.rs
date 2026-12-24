//! A copied text or address opened with no paste box to type into: what a
//! finger brings a reading in by.

use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use crate::client::article::is_url;
use crate::common::command::{Args, Outcome};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use bevy_ecs::system::In;
use rust_i18n::t;

use super::{Opening, open_url};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::Owed;

/// What the clipboard is read through: the system's, or a stand-in a test
/// puts in its place.
#[derive(Resource, Debug)]
pub struct Clipboard(pub fn() -> Result<String, String>);

impl Default for Clipboard {
    fn default() -> Self {
        Self(crate::client::clipboard::read)
    }
}

impl Clipboard {
    /// Starts reading the clipboard on a thread of its own: the system asks
    /// whatever copied last for the text, which may be slow to answer or,
    /// on Wayland, never do.
    ///
    /// # Errors
    ///
    /// No thread could be started.
    pub fn read(&self) -> std::io::Result<Owed<Result<String, String>>> {
        Owed::spawn("langdu-clipboard", self.0)
    }
}

/// How long the frame a read is asked for in waits on it, so what answers
/// at once, as nearly everything does, is there before another key is.
pub const PATIENCE: Duration = Duration::from_millis(100);

/// The clipboard being read, to open what it holds.
#[derive(Resource)]
pub struct ClipboardRead(Owed<Result<String, String>>);

/// Starts reading the clipboard, for [`settle_clipboard`] to open what it
/// holds. What a finger opens a copied text by, with no paste box to type
/// into.
///
/// A read still standing is let go of, so one that never ends does not
/// keep the next from starting.
pub fn open_clipboard(_: In<Args>, clipboard: Res<Clipboard>, mut commands: Commands) -> Outcome {
    match clipboard.read() {
        Ok(reading) => {
            commands.insert_resource(ClipboardRead(reading));
            Outcome::Done
        }
        Err(why) => Outcome::refused(t!("clipboard.unreadable", why = why)),
    }
}

/// Opens what the clipboard held once it has been read: an address by
/// fetching its article, any other text as a pasted one. Says why where
/// there is nothing to open.
pub fn settle_clipboard(
    reading: Option<Res<ClipboardRead>>,
    registry: Res<Registry>,
    mut opening: Opening,
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) {
    let Some(reading) = reading else {
        return;
    };
    let heard = if reading.is_changed() {
        reading.0.heard_within(PATIENCE)
    } else {
        reading.0.heard()
    };
    let copied = match heard {
        Ok(copied) => copied,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err(t!("clipboard.interrupted").into_owned()),
    };
    commands.remove_resource::<ClipboardRead>();
    match copied {
        Err(why) => toasts.warn(t!("clipboard.unreadable", why = why)),
        Ok(copied) if copied.trim().is_empty() => toasts.warn(t!("clipboard.empty")),
        Ok(copied) if is_url(copied.trim()) => {
            open_url(&registry, &mut commands, copied.trim());
        }
        Ok(copied) => opening.open_paste(copied),
    }
}

#[cfg(test)]
mod tests;

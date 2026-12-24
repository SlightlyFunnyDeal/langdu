//! How fast the voice is played: a step slower or faster, from a key or
//! the palette, kept in the settings file as the Settings form keeps it.
//!
//! The sentence sounding keeps the speed it started at; the change is the
//! next one's, since [`crate::ui::voice::feeding::feed_player`] reads the speed
//! as a sentence starts.

use crate::client::settings::Setting;
use crate::common::command::{Args, Outcome};
use bevy_ecs::prelude::ResMut;
use bevy_ecs::system::{In, SystemParam};
use rust_i18n::t;

use crate::ui::chrome::toast::Toasts;
use crate::ui::settings::Preferences;

/// What a step reaches: the speed and its file, and what the reader is
/// told.
#[derive(SystemParam)]
pub struct Stepping<'w> {
    preferences: ResMut<'w, Preferences>,
    toasts: ResMut<'w, Toasts>,
}

impl Stepping<'_> {
    /// Takes a step faster or slower from the speed set, keeping it and
    /// saying what it now is, or refusing past either end.
    fn step(&mut self, is_faster: bool) -> Outcome {
        let speed = self.preferences.settings().speed;
        let Some(stepped) = speed.stepped(is_faster) else {
            let speed = speed.label();
            return Outcome::refused(if is_faster {
                t!("speed.fastest", speed = speed)
            } else {
                t!("speed.slowest", speed = speed)
            });
        };
        if let Err(why) = self.preferences.change(&Setting::Speed(stepped)) {
            self.toasts.warn(why);
        }
        self.toasts.say(t!("speed.set", speed = stepped.label()));
        Outcome::Done
    }
}

/// Plays the voice a step slower.
pub fn slower(_: In<Args>, mut stepping: Stepping) -> Outcome {
    stepping.step(false)
}

/// Plays the voice a step faster.
pub fn faster(_: In<Args>, mut stepping: Stepping) -> Outcome {
    stepping.step(true)
}

#[cfg(test)]
mod tests;

//! The keys a binding names, what is held with one, and how each is written
//! for a reader to press.

use rust_i18n::t;

/// A key a binding names.
///
/// Only the keys bound to something, so a table entry cannot name a key
/// no frontend translates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// One printable character, as it is typed.
    Character(&'static str),
    /// Return.
    Enter,
    /// Tab.
    Tab,
    /// Escape.
    Escape,
    /// An arrow, by where it points.
    ArrowUp,
    /// Downward.
    ArrowDown,
    /// Leftward.
    ArrowLeft,
    /// Rightward.
    ArrowRight,
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
    /// The first function key.
    F1,
}

impl Key {
    /// What the W3C's `KeyboardEvent.key` calls it: how a key with no
    /// symbol of its own is written for a reader.
    const fn name(self) -> &'static str {
        match self {
            Self::Character(character) => character,
            Self::Enter => "Enter",
            Self::Tab => "Tab",
            Self::Escape => "Escape",
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowRight => "ArrowRight",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Home => "Home",
            Self::End => "End",
            Self::F1 => "F1",
        }
    }

    /// Whether it is one of the four arrows, which read as one key when
    /// written side by side.
    #[must_use]
    pub const fn is_arrow(self) -> bool {
        matches!(
            self,
            Self::ArrowUp | Self::ArrowDown | Self::ArrowLeft | Self::ArrowRight
        )
    }
}

/// What is held down with a key: nothing, Control, Alt, or Shift.
///
/// Shift is only ever held with a named key - an arrow, say - since a
/// printable character carries its own: `?` is the key, not Shift and `/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// The key alone.
    Bare,
    /// Under Control, which is a chord.
    Ctrl,
    /// Under Alt.
    Alt,
    /// Under Shift.
    Shift,
}

impl Held {
    /// What it is written with, ahead of the key held under it.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Bare => "",
            Self::Ctrl => "Ctrl+",
            Self::Alt => "Alt+",
            Self::Shift => "Shift+",
        }
    }
}

/// How `key` is written for a reader to press, under `held`: what a hint,
/// a help row and a palette badge show.
#[must_use]
pub fn spelled(key: &Key, held: Held) -> String {
    format!("{}{}", held.prefix(), spelled_bare(key, held))
}

/// The same without [`Held::prefix`] ahead of it, for a run of keys
/// written under one.
#[must_use]
pub fn spelled_bare(key: &Key, held: Held) -> String {
    match key {
        Key::Character(" ") => t!("key.space").into_owned(),
        Key::Character(character) if matches!(held, Held::Ctrl | Held::Alt) => {
            character.to_uppercase()
        }
        Key::Character(character) => (*character).to_owned(),
        Key::Escape => "Esc".to_owned(),
        Key::ArrowUp => "↑".to_owned(),
        Key::ArrowDown => "↓".to_owned(),
        Key::ArrowLeft => "←".to_owned(),
        Key::ArrowRight => "→".to_owned(),
        Key::PageUp => "PgUp".to_owned(),
        Key::PageDown => "PgDn".to_owned(),
        other => other.name().to_owned(),
    }
}

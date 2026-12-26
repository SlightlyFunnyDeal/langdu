//! The keys in force: the binding table, with whatever keys a reader has
//! given a command in its place.
//!
//! An entry names a line the table binds - `playback-toggle`, or
//! `focus-move up` - and the keys it answers to instead. Who a key reaches
//! stays the table's to say, so a new key on a command reaches whoever its
//! old one did.

use std::borrow::Cow;

use rust_i18n::t;

use crate::common::command::{IN_A_PAGE, is_there, other};
use crate::common::keys::{Binding, Held, Holder, Key, When, bindings, spelled};

/// Every printable ASCII character, so a key a reader names is a slice of
/// this rather than a string the table would have to own.
const PRINTABLE: &str = "!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ\
                         [\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";

/// What a held key is written with in an entry, ahead of the key under it.
const HELD_PREFIXES: [(&str, Held); 6] = [
    ("ctrl-", Held::Ctrl),
    ("ctrl+", Held::Ctrl),
    ("alt-", Held::Alt),
    ("alt+", Held::Alt),
    ("shift-", Held::Shift),
    ("shift+", Held::Shift),
];

/// The key the palette always keeps, so every command stays in reach.
const PALETTE_KEY: Key = Key::F1;

/// An entry that was not taken as it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remark {
    /// It names no line a key is bound to; the entry is left out.
    UnknownCommand(String),
    /// One of its keys is spelled as no key is; the entry is left out.
    UnreadKey {
        /// The line the entry names.
        command: String,
        /// The spelling that did not read.
        key: String,
    },
    /// One of its keys reaches someone another command's already does
    /// there; that key is left to the command that had it first.
    Conflict {
        /// The line that lost the key.
        command: String,
        /// The key, as it is pressed.
        key: String,
        /// The line that kept it.
        kept: &'static str,
    },
}

impl Remark {
    /// What the reader is told of it.
    #[must_use]
    pub fn message(&self) -> Cow<'static, str> {
        match self {
            Self::UnknownCommand(command) => t!("keys.unknown-command", command = command),
            Self::UnreadKey { command, key } => {
                t!("keys.unread-key", command = command, key = key)
            }
            Self::Conflict { command, key, kept } => {
                t!("keys.conflict", command = command, key = key, kept = kept)
            }
        }
    }
}

/// The bindings in force, scanned in order as the table is.
#[derive(Debug, Clone)]
pub struct Keymap(Vec<Binding>);

impl Default for Keymap {
    fn default() -> Self {
        Self(bound(IN_A_PAGE).copied().collect())
    }
}

impl Keymap {
    /// The table with each of `entries` - a line, and the keys it answers
    /// to instead - put in place of what the table binds that line to, and
    /// what was not taken as written.
    #[must_use]
    pub fn with_overrides(entries: &[(String, Vec<String>)]) -> (Self, Vec<Remark>) {
        let mut remarks = Vec::new();
        let mut replaced: Vec<(&'static str, Vec<(Key, Held)>)> = Vec::new();
        for (line, keys) in entries {
            match read_entry(line, keys) {
                Ok(entry) => replaced.push(entry),
                Err(remark) => remarks.push(remark),
            }
        }
        let written = rewritten(&replaced);
        let (kept, conflicts) = without_conflicts(written);
        remarks.extend(conflicts);
        (Self(kept), remarks)
    }

    /// Every binding, in the order a press is matched against them.
    #[must_use]
    pub fn bindings(&self) -> &[Binding] {
        &self.0
    }

    /// The first binding of `line`, if a key is bound to it.
    #[must_use]
    pub fn binding_for(&self, line: &str) -> Option<&Binding> {
        self.0.iter().find(|binding| binding.line == line)
    }

    /// How the first key bound to `line` is written, if a key is.
    #[must_use]
    pub fn key_for(&self, line: &str) -> Option<String> {
        (self.binding_for(line)).map(|binding| spelled(&binding.key, binding.held))
    }

    /// The same, or the command itself, which the palette takes, where a
    /// reader's own keys left it none.
    #[must_use]
    pub fn named_for(&self, line: &str) -> String {
        self.key_for(line).unwrap_or_else(|| line.to_owned())
    }
}

/// The table's bindings of the commands there are `in_a_page`, or in the
/// installed reader.
fn bound(in_a_page: bool) -> impl Iterator<Item = &'static Binding> {
    bindings().iter().filter(move |binding| {
        let command = binding.line.split(' ').next().unwrap_or_default();
        is_there(command, in_a_page)
    })
}

/// An entry as the line it replaces, borrowed from the table, and its
/// keys.
fn read_entry(line: &str, keys: &[String]) -> Result<(&'static str, Vec<(Key, Held)>), Remark> {
    let Some(bound) = bindings().iter().find(|binding| binding.line == line) else {
        return Err(Remark::UnknownCommand(line.to_owned()));
    };
    let read = keys
        .iter()
        .map(|key| {
            key_named(key).ok_or_else(|| Remark::UnreadKey {
                command: line.to_owned(),
                key: key.clone(),
            })
        })
        .collect::<Result<_, _>>()?;
    Ok((bound.line, read))
}

/// The key a reader's spelling names, and what is held with it: `space`,
/// `ctrl-x`, `alt-up`, `shift-right`, `f1`, `pgdn`, or one printable character. A
/// character under Shift is refused, since it is written as itself: `?`,
/// not `shift-/`.
#[must_use]
pub fn key_named(spelling: &str) -> Option<(Key, Held)> {
    let lowered = spelling.to_ascii_lowercase();
    let (name, held) = HELD_PREFIXES
        .iter()
        .find_map(|(prefix, held)| Some((lowered.strip_prefix(prefix)?, *held)))
        .unwrap_or((lowered.as_str(), Held::Bare));
    let key = match name {
        "space" => Key::Character(" "),
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "esc" | "escape" => Key::Escape,
        "up" => Key::ArrowUp,
        "down" => Key::ArrowDown,
        "left" => Key::ArrowLeft,
        "right" => Key::ArrowRight,
        "pgup" | "pageup" => Key::PageUp,
        "pgdn" | "pagedown" => Key::PageDown,
        "home" => Key::Home,
        "end" => Key::End,
        "f1" => Key::F1,
        _ if matches!(held, Held::Ctrl | Held::Alt) => Key::Character(printable(name)?),
        _ => Key::Character(printable(spelling)?),
    };
    let is_shifted_character = held == Held::Shift && matches!(key, Key::Character(_));
    (!is_shifted_character).then_some((key, held))
}

/// `character` as a slice of [`PRINTABLE`], if it is one character of it.
fn printable(character: &str) -> Option<&'static str> {
    let mut characters = character.chars();
    let (Some(only), None) = (characters.next(), characters.next()) else {
        return None;
    };
    PRINTABLE
        .find(only)
        .map(|at| &PRINTABLE[at..at + only.len_utf8()])
}

/// The table with each replaced line's rows standing for its new keys,
/// one per key for every guard the line was bound under, at the place of
/// its first row under that guard. The palette keeps its key whatever it
/// was given.
fn rewritten(replaced: &[(&'static str, Vec<(Key, Held)>)]) -> Vec<Binding> {
    let mut written = Vec::new();
    for binding in bound(IN_A_PAGE) {
        let Some((line, keys)) = replaced.iter().find(|(line, _)| *line == binding.line) else {
            written.push(*binding);
            continue;
        };
        if is_palette_key(binding) {
            written.push(*binding);
            continue;
        }
        if written_guard(&written, line, binding.when) {
            continue;
        }
        written.extend(keys.iter().map(|(key, held)| Binding {
            key: *key,
            held: *held,
            ..*binding
        }));
    }
    written
}

/// Whether `line`'s new keys were already written under `when`.
fn written_guard(written: &[Binding], line: &str, when: When) -> bool {
    written
        .iter()
        .any(|binding| binding.line == line && binding.when == when && !is_palette_key(binding))
}

fn is_palette_key(binding: &Binding) -> bool {
    binding.line == other::PALETTE_OPEN.name
        && binding.key == PALETTE_KEY
        && binding.held == Held::Bare
}

/// Whether some holder is reached by both guards.
fn overlap(one: When, other: When) -> bool {
    Holder::ALL
        .into_iter()
        .any(|holder| one.allows(holder) && other.allows(holder))
}

/// `written` less every key another line already has for a holder it
/// reaches, the palette's key being had before anything else's.
fn without_conflicts(written: Vec<Binding>) -> (Vec<Binding>, Vec<Remark>) {
    let palette = written.iter().copied().find(is_palette_key);
    let mut kept: Vec<Binding> = Vec::new();
    let mut remarks = Vec::new();
    for binding in written {
        let holder = palette
            .iter()
            .filter(|_| !is_palette_key(&binding))
            .chain(&kept)
            .find(|had| {
                had.key == binding.key
                    && had.held == binding.held
                    && had.line != binding.line
                    && overlap(had.when, binding.when)
            });
        let Some(had) = holder else {
            kept.push(binding);
            continue;
        };
        let remark = Remark::Conflict {
            command: binding.line.to_owned(),
            key: spelled(&binding.key, binding.held),
            kept: had.line,
        };
        // One per key, though the line may lose it under several guards.
        if !remarks.contains(&remark) {
            remarks.push(remark);
        }
    }
    (kept, remarks)
}

#[cfg(test)]
mod tests;

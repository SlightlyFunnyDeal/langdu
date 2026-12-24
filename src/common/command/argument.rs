//! What an argument may be, for the arguments that have a vocabulary.
//!
//! Each keeps one table of spelling and meaning beside the type that means
//! it, so what completes an argument and what parses it cannot come to
//! differ: two lists would be one typo from a key that offers what it
//! refuses. They are here rather than beside what acts on them because a
//! frontend acts in its own way and every frontend spells them alike.

use crate::common::command::named;

/// Where an arrow points on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Towards the top of the screen.
    Up,
    /// Towards the bottom.
    Down,
    /// Towards the left edge.
    Left,
    /// Towards the right edge.
    Right,
}

impl Direction {
    /// How each is written as an argument.
    pub const SPELLINGS: [(&'static str, Self); 4] = [
        ("up", Self::Up),
        ("down", Self::Down),
        ("left", Self::Left),
        ("right", Self::Right),
    ];

    /// The direction `written` names.
    #[must_use]
    pub fn named(written: &str) -> Option<Self> {
        named(&Self::SPELLINGS, written)
    }
}

/// How much a clear threw away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleared {
    /// What the text being read has been given.
    Text,
    /// Everything either cache holds.
    Everything,
}

impl Cleared {
    /// How each is written as an argument.
    pub const SPELLINGS: [(&'static str, Self); 2] =
        [("text", Self::Text), ("all", Self::Everything)];

    /// The scope `written` names.
    #[must_use]
    pub fn named(written: &str) -> Option<Self> {
        named(&Self::SPELLINGS, written)
    }
}

/// Which way a job moves in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Nearer the front, so it is worked sooner.
    Up,
    /// Further back.
    Down,
}

impl Move {
    /// How each is written as an argument.
    pub const SPELLINGS: [(&'static str, Self); 2] = [("up", Self::Up), ("down", Self::Down)];

    /// The move `written` names.
    #[must_use]
    pub fn named(written: &str) -> Option<Self> {
        named(&Self::SPELLINGS, written)
    }
}

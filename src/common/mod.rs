//! The rules every frontend must agree on.
//!
//! Every frontend reads the same books, keeps the same clips, and answers
//! to the same commands, so what the frontends must not disagree about is
//! written once here rather than in whichever of them wrote it first: what
//! a clip is and what it is called, where a word falls in one, what a pass
//! may cost, and the vocabulary a reader asks with.
//!
//! Nothing here names a platform - no filesystem, no thread, no terminal,
//! no framework.

pub mod batch;
pub mod clip;
pub mod command;
pub mod i18n;
pub mod keymap;
pub mod keys;
pub mod matching;
pub mod naming;
pub mod saved;
pub mod suggest;
#[cfg(test)]
pub(crate) mod tests;
pub mod text;
pub mod timeline;
pub mod voice;
pub mod words;

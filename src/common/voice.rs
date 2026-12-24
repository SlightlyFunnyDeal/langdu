//! What a voice is asked for, in the words the checkpoint knows.
//!
//! Both frontends ask the same checkpoint to read the same sentences, and a
//! clip is kept under the sentence and the voice alone — so two frontends
//! disagreeing about what language to read in would be the same key over
//! different audio. The speaker is here beside it for a softer reason: a
//! reader who has chosen nothing should be read to by the same voice
//! wherever they opened the book.

/// The checkpoint's own name for the language it reads Chinese as.
pub const LANGUAGE: &str = "chinese";

/// The checkpoint's standard Mandarin voice, which a reader who names none
/// is read to by.
pub const DEFAULT_SPEAKER: &str = "vivian";

//! What a reader currently offers a command.
//!
//! Availability is decided against a snapshot rather than against whatever
//! a frontend holds its state in, so it is a pure question a test answers
//! with no app at all, and a palette asks it of every row it draws without
//! reaching for state per row.

use rust_i18n::t;

use crate::common::command::argument::{Cleared, Direction, Move};
use crate::common::command::{Requires, Source, spelled};

/// What a command is refused for with no text read in. One wording per
/// requirement, so every command lacking the same thing says the same
/// sentence.
fn no_text() -> String {
    t!("refused.no-text").into_owned()
}

/// The same with a book open whose chapter holds no sentences, such as
/// a cover that is only a picture.
fn no_text_here() -> String {
    t!("refused.no-text-here").into_owned()
}

/// The same with the paste box closed.
fn no_import() -> String {
    t!("refused.no-import").into_owned()
}

/// The same for a session with no checkpoint to translate with, which the
/// band showing a translation says too.
#[must_use]
pub fn no_translator() -> String {
    t!("refused.no-translator").into_owned()
}

/// And for one with no voice: no checkpoint fetched, or none that would
/// load.
fn no_voice() -> String {
    t!("refused.no-voice").into_owned()
}

/// The reader state a command's requirements are checked against.
// Yes-or-no facts rather than a state with six bits: each is asked by a
// different requirement and answered from a different place, and nothing
// here is a mode. Text implies an open book, but not the other way round.
#[expect(clippy::struct_excessive_bools, reason = "six separately asked facts")]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommandContext {
    /// Whether anything is being read.
    pub is_open: bool,
    /// Whether the open chapter has sentences.
    pub has_text: bool,
    /// Whether a reading is under way, held or not, which goes on over a
    /// chapter with none.
    pub is_reading: bool,
    /// Whether the paste box stands, which is what there is a typed text
    /// to read from or to leave.
    pub is_importing: bool,
    /// Whether there is a checkpoint to translate with. A model that
    /// failed to read is one there is not: nothing will translate this
    /// session, and a command that says so is more use than a job that
    /// fails.
    pub has_translator: bool,
    /// Whether there is a voice to speak with, under the same rule: one
    /// still loading is a voice, since the queue waits for it, and one
    /// that failed to load is not.
    pub has_voice: bool,
}

impl CommandContext {
    /// A reader holding everything a command could ask for.
    #[cfg(test)]
    pub const EVERYTHING: Self = Self {
        is_open: true,
        has_text: true,
        is_reading: true,
        is_importing: true,
        has_translator: true,
        has_voice: true,
    };

    /// Why `requires` is not met, if it is not.
    #[must_use]
    pub fn unmet(&self, requires: Requires) -> Option<String> {
        match requires {
            Requires::Importing if self.is_importing => None,
            Requires::Importing => Some(no_import()),
            // Nothing open is the shortfall to name, ahead of any model.
            Requires::Book
            | Requires::Text
            | Requires::TextOrReading
            | Requires::Translation
            | Requires::Speech
                if !self.is_open =>
            {
                Some(no_text())
            }
            Requires::Nothing | Requires::Book => None,
            Requires::Text if self.has_text => None,
            Requires::TextOrReading if self.has_text || self.is_reading => None,
            Requires::Text | Requires::TextOrReading => Some(no_text_here()),
            Requires::Translation if self.has_translator => None,
            Requires::Translation => Some(no_translator()),
            Requires::Speech if self.has_voice => None,
            Requires::Speech => Some(no_voice()),
        }
    }
}

/// What an argument of this kind may be completed to.
///
/// Read off the same table its command parses the argument with, so the
/// list offered is by construction the list accepted.
#[must_use]
pub fn candidates(source: Source) -> Vec<&'static str> {
    match source {
        Source::Free | Source::Page => Vec::new(),
        Source::Scope => spelled(&Cleared::SPELLINGS),
        Source::Direction => spelled(&Direction::SPELLINGS),
        Source::Shift => spelled(&Move::SPELLINGS),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CommandContext, candidates, no_import, no_text, no_text_here, no_translator, no_voice,
    };
    use crate::common::command::argument::{Cleared, Direction};
    use crate::common::command::{Requires, Source};

    #[test]
    fn a_bare_reader_meets_only_the_empty_requirement() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let context = CommandContext::default();

        assert_eq!(context.unmet(Requires::Nothing), None);
        assert_eq!(context.unmet(Requires::Book), Some(no_text()));
        assert_eq!(context.unmet(Requires::Text), Some(no_text()));
        assert_eq!(context.unmet(Requires::Importing), Some(no_import()));
        assert_eq!(context.unmet(Requires::Translation), Some(no_text()));
        assert_eq!(context.unmet(Requires::Speech), Some(no_text()));
    }

    /// A book open on a chapter of no sentences, such as a cover that is
    /// only a picture, still turns and still queues; only what acts on a
    /// word is refused, and for the page rather than for an empty reader.
    #[test]
    fn a_wordless_chapter_refuses_only_what_needs_a_word() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let context = CommandContext {
            is_open: true,
            ..CommandContext::default()
        };

        assert_eq!(context.unmet(Requires::Book), None);
        assert_eq!(context.unmet(Requires::Text), Some(no_text_here()));
        assert_eq!(context.unmet(Requires::TextOrReading), Some(no_text_here()));
        assert_eq!(context.unmet(Requires::Translation), Some(no_translator()));
        assert_eq!(context.unmet(Requires::Speech), Some(no_voice()));

        let context = CommandContext {
            is_reading: true,
            ..context
        };
        assert_eq!(context.unmet(Requires::TextOrReading), None);
        assert_eq!(context.unmet(Requires::Text), Some(no_text_here()));
    }

    /// What is offered is what is accepted, which is the point of reading
    /// both off one table.
    #[test]
    fn everything_an_argument_offers_is_something_its_command_parses() {
        assert_eq!(candidates(Source::Scope), ["text", "all"]);
        for scope in candidates(Source::Scope) {
            assert!(
                Cleared::named(scope).is_some(),
                "{scope} is offered but not read"
            );
        }
        for direction in candidates(Source::Direction) {
            assert!(Direction::named(direction).is_some());
        }
        assert_eq!(candidates(Source::Free), [] as [&str; 0]);
    }

    #[test]
    fn each_bit_answers_for_its_own_requirement() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let context = CommandContext {
            is_open: true,
            has_text: true,
            is_reading: false,
            is_importing: false,
            has_translator: true,
            has_voice: false,
        };

        assert_eq!(context.unmet(Requires::Text), None);
        assert_eq!(context.unmet(Requires::Importing), Some(no_import()));
        assert_eq!(context.unmet(Requires::Translation), None);
        assert_eq!(context.unmet(Requires::Speech), Some(no_voice()));
    }
}

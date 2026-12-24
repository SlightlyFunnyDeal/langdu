//! Every command the reader understands.
//!
//! One table, so adding something the reader can be asked is an entry and
//! a system rather than a new arm in a key match, and so nothing it can do
//! is reachable by only one of the ways of asking - nor by only one of the
//! frontends, each of which binds these names to systems of its own.

pub mod book;
pub mod other;
pub mod reading;
pub mod voice;
pub mod words;

use crate::common::command::{CommandSpec, Param, Source};

/// Where an export is written. Typed rather than picked, and optional: a
/// reader who names nothing gets the file named after the book's own.
const PATH_PARAM: &[Param] = &[Param {
    name: "path",
    source: Source::Free,
}];

const SHIFT_PARAM: &[Param] = &[Param {
    name: "shift",
    source: Source::Shift,
}];

/// Every command, in the order they will be offered: what a reader reaches
/// for most, first. The palette lists them so when nothing is typed, and a
/// typed query's ties fall back to it, so the groups' files do not set it.
pub static COMMANDS: &[CommandSpec] = &[
    other::PALETTE_OPEN,
    other::SHEET_OPEN,
    other::HELP_OPEN,
    voice::PLAYBACK_TOGGLE,
    voice::SENTENCE_REPLAY,
    voice::SENTENCE_LOOP,
    voice::SENTENCE_SHADOW,
    words::DICTIONARY_TOGGLE,
    words::DICTIONARY_CLOSE,
    words::CARD_DICTIONARY_PICK,
    words::DICTIONARY_NEXT,
    words::DICTIONARY_PREVIOUS,
    reading::PAGE_NEXT,
    reading::PAGE_PREVIOUS,
    reading::TRANSLATION_TOGGLE,
    reading::CONTENTS_TOGGLE,
    reading::CONTENTS_CLOSE,
    reading::CHAPTER_NEXT,
    reading::CHAPTER_PREVIOUS,
    reading::PAGE_GO,
    reading::SENTENCE_NEXT,
    reading::SENTENCE_PREVIOUS,
    reading::FOCUS_MOVE,
    reading::FOCUS_PART,
    reading::FOCUS_STRIDE,
    reading::CHAPTER_MOVE,
    reading::LINE_START,
    reading::LINE_END,
    reading::ORIENTATION_TOGGLE,
    reading::TONES_TOGGLE,
    reading::PINYIN_TOGGLE,
    reading::CARD_READING_NEXT,
    book::FIND_OPEN,
    book::FIND_GO,
    book::JUMP_BACK,
    book::PAGE_OPEN,
    book::PASTE_OPEN,
    book::RECENT_OPEN,
    book::BOOK_OPEN,
    book::CLIPBOARD_OPEN,
    book::ARTICLE_REFRESH,
    book::RECENT_REMOVE,
    book::URL_OPEN,
    book::IMPORT_LOAD,
    book::IMPORT_CANCEL,
    voice::RESPEAK,
    words::RETRANSLATE,
    other::CACHE_CLEAR,
    other::SETTINGS_OPEN,
    other::DICTIONARIES_OPEN,
    other::FETCH,
    voice::QUEUE_CHAPTER,
    book::EXPORT,
    words::TRANSLATE_CHAPTER,
    voice::QUEUE_BOOK,
    words::TRANSLATE_BOOK,
    voice::JOB_START,
    voice::JOB_PAUSE,
    voice::JOB_CANCEL,
    voice::JOB_MOVE,
    words::WORD_SAVE,
    words::WORD_SPEAK,
    words::WORDS_OPEN,
    book::NEWS_OPEN,
    book::NEWS_REFRESH,
    book::NEWS_SOURCE,
    book::FEED_ADD,
    book::FEED_REMOVE,
    book::NEWS_REMOVE,
    book::NEWS_READ,
    book::LINKS_OPEN,
    book::LINKS_READ,
    book::LINKS_LATER,
    book::LATER_ADD,
    words::WORD_OPEN,
    words::WORD_REMOVE,
    words::WORDS_EXPORT,
    voice::SPEED_SLOWER,
    voice::SPEED_FASTER,
    voice::AUTO_QUEUE,
    voice::AUTO_TRANSLATE,
    other::MESSAGES_OPEN,
    words::DICTIONARY_ENABLE,
    words::DICTIONARY_FETCH,
    words::DICTIONARY_MOVE,
    words::DICTIONARY_IMPORT,
    words::DICTIONARY_REMOVE,
    other::OVERLAY_CLOSE,
    other::LIST_NEXT,
    other::LIST_PREVIOUS,
    other::LIST_PAGE_DOWN,
    other::LIST_PAGE_UP,
    other::LIST_FIRST,
    other::LIST_LAST,
    other::CONFIRM_SWITCH,
    other::CONFIRM_CANCEL,
    other::TAB_PREVIOUS,
    other::TAB_NEXT,
    other::TAB_GO,
    other::FORM_NEXT,
    other::FORM_PREVIOUS,
    other::CHOICE_NEXT,
    other::CHOICE_PREVIOUS,
    other::VOICE_PICK,
    other::FORM_TOGGLE,
    other::QUIT,
];

/// The command `token` names, if it names one.
#[must_use]
pub fn find(token: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.is_named(token))
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, find};
    use crate::common::command::{CommandSpec, Source};

    #[test]
    fn no_two_commands_answer_to_the_same_token() {
        let tokens: Vec<&str> = COMMANDS.iter().flat_map(CommandSpec::tokens).collect();

        for token in &tokens {
            let claims = tokens.iter().filter(|other| *other == token).count();
            assert_eq!(claims, 1, "{token} is claimed {claims} times");
        }
    }

    /// A name is what a binding writes and what is typed without an input
    /// method; the alias is where the Chinese spelling goes, so a reader of
    /// a Chinese text never has to leave their input method to ask.
    #[test]
    fn every_command_is_documented_and_typeable_in_both_scripts() {
        for spec in COMMANDS {
            assert_ne!(
                spec.doc(),
                format!("command.{}.doc", spec.name),
                "{} says nothing of itself",
                spec.name
            );
            assert!(spec.name.is_ascii(), "{} is not typeable", spec.name);
            assert!(
                spec.aliases.iter().any(|alias| !alias.is_ascii()),
                "{} has no Chinese spelling",
                spec.name
            );
        }
    }

    /// The sheet runs what it lists from a tap, asking for a page or a
    /// scope and nothing else, so a command that must be told a way to move
    /// is not listed; nor is one that means nothing outside its overlay.
    #[test]
    fn a_command_the_sheet_lists_can_be_run_from_a_tap() {
        for spec in COMMANDS.iter().filter(|spec| spec.group.is_some()) {
            assert!(spec.is_offered, "{} acts on nothing", spec.name);
            assert!(
                spec.params
                    .iter()
                    .all(|param| !matches!(param.source, Source::Direction | Source::Shift)),
                "{} needs a way to move",
                spec.name
            );
        }
    }

    /// A command is reached by either spelling, since that is the whole of
    /// what an alias is for.
    #[test]
    fn a_command_is_found_by_either_of_its_spellings() {
        let by_name = find("quit").expect("a command");
        let by_alias = find("離開").expect("the same command");

        assert_eq!(by_name.name, by_alias.name);
        assert!(find("nonesuch").is_none());
    }
}

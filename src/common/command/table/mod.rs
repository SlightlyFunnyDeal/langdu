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
static COMMANDS: &[CommandSpec] = &[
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

/// Whether this build is a page of a browser.
pub const IN_A_PAGE: bool = cfg!(target_arch = "wasm32");

/// The commands a page has no way to do: a tab is closed rather than quit,
/// the clipboard is read only by a paste, and a page fetches nothing but its
/// voice and has nowhere to write a file.
const NOT_IN_A_PAGE: &[&str] = &[
    other::QUIT.name,
    book::CLIPBOARD_OPEN.name,
    book::PAGE_OPEN.name,
    book::URL_OPEN.name,
    book::ARTICLE_REFRESH.name,
    book::NEWS_OPEN.name,
    book::NEWS_REFRESH.name,
    book::NEWS_SOURCE.name,
    book::FEED_ADD.name,
    book::FEED_REMOVE.name,
    book::NEWS_REMOVE.name,
    book::NEWS_READ.name,
    book::LINKS_OPEN.name,
    book::LINKS_READ.name,
    book::LINKS_LATER.name,
    book::LATER_ADD.name,
    book::EXPORT.name,
    words::WORDS_EXPORT.name,
    words::WORD_SPEAK.name,
    words::RETRANSLATE.name,
    words::TRANSLATE_CHAPTER.name,
    words::TRANSLATE_BOOK.name,
    voice::AUTO_TRANSLATE.name,
    other::DICTIONARIES_OPEN.name,
    words::DICTIONARY_ENABLE.name,
    words::DICTIONARY_FETCH.name,
    words::DICTIONARY_MOVE.name,
    words::DICTIONARY_IMPORT.name,
    words::DICTIONARY_REMOVE.name,
];

/// Whether the command called `name` is there `in_a_page`, or in the
/// installed reader, which has every one.
pub fn is_there(name: &str, in_a_page: bool) -> bool {
    !(in_a_page && NOT_IN_A_PAGE.contains(&name))
}

/// The commands this build has, in the order they are offered.
pub fn commands() -> impl Iterator<Item = &'static CommandSpec> {
    commands_in(IN_A_PAGE)
}

/// The commands there are `in_a_page`, or in the installed reader.
fn commands_in(in_a_page: bool) -> impl Iterator<Item = &'static CommandSpec> {
    (COMMANDS.iter()).filter(move |spec| is_there(spec.name, in_a_page))
}

/// The command `token` names, if it names one this build has.
#[must_use]
pub fn find(token: &str) -> Option<&'static CommandSpec> {
    commands().find(|spec| spec.is_named(token))
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, NOT_IN_A_PAGE, commands, commands_in, find};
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

    /// The palette, the sheet and the keys all read what is left, so what
    /// needs a file, the network or a translator is gone from each at once,
    /// and what only reads stays.
    #[test]
    fn a_page_has_no_command_it_cannot_do() {
        let left: Vec<&str> = commands_in(true).map(|spec| spec.name).collect();

        assert_eq!(left.len(), COMMANDS.len() - NOT_IN_A_PAGE.len());
        for gone in ["quit", "news-open", "words-export", "translate-book"] {
            assert!(!left.contains(&gone), "{gone} is in a page");
        }
        for kept in ["book-open", "paste-open", "playback-toggle", "fetch"] {
            assert!(left.contains(&kept), "{kept} is not in a page");
        }
        assert_eq!(commands().count(), COMMANDS.len(), "the installed reader");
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

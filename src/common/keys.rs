//! What the keys do.
//!
//! A key names a command, written as it would be typed, so the bindings
//! are one table rather than a branch in each system and a binding cannot
//! come to claim something the reader no longer does. The keys are named
//! here rather than in a framework's spelling, since two frontends read
//! presses through different libraries and mean the same thing by them.

use crate::common::command::{Args, CommandSpec, other, parsed};

mod key;

pub use key::{Held, Key, spelled, spelled_bare};

/// What has the keyboard.
///
/// More than two, because a plain letter means something different in
/// each: a command to the reader, and a character to the paste box or the
/// palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    /// Nothing has taken it, so the reader has it.
    Reader,
    /// The box a text is pasted into, to be read.
    Import,
    /// A box a book is chosen in: a file, or a page's address.
    Choosing,
    /// The list of books read before.
    Recent,
    /// The line a command is typed on.
    Palette,
    /// The list of places in the book.
    Contents,
    /// The queue of chapters to speak.
    Jobs,
    /// The list of every key, filtered by what is typed.
    Help,
    /// The drawer of everything said this session.
    Messages,
    /// A question asked before something that cannot be undone.
    Confirm,
    /// The form the settings are changed in.
    Settings,
    /// The list of dictionaries a card offers.
    Dictionaries,
    /// The box a dictionary is imported in, over that list.
    DictionaryImport,
    /// The list of saved words.
    Words,
    /// Every command, as buttons for a finger.
    Sheet,
    /// The latest items of every feed followed.
    News,
    /// The box a feed is added in, over the feeds.
    NewsAdd,
    /// The feeds followed, the settings overlay's Sources tab.
    Sources,
    /// The dictionaries holding the card's word, listed from its foot.
    CardList,
    /// The pages the article being read links to.
    Links,
    /// Every voice's speakers, one picked to read.
    Voices,
    /// What langdu is built from and fetches, the settings overlay's About
    /// tab.
    About,
    /// The line looked for in the book, over the sentences that hold it.
    Find,
}

impl Holder {
    /// Every one there is, so what a guard reaches can be worked out
    /// rather than listed a second time.
    pub const ALL: [Self; 23] = [
        Self::Reader,
        Self::Import,
        Self::Choosing,
        Self::Recent,
        Self::Palette,
        Self::Contents,
        Self::Jobs,
        Self::Help,
        Self::Messages,
        Self::Confirm,
        Self::Settings,
        Self::Dictionaries,
        Self::DictionaryImport,
        Self::Words,
        Self::Sheet,
        Self::News,
        Self::NewsAdd,
        Self::Sources,
        Self::CardList,
        Self::Links,
        Self::Voices,
        Self::About,
        Self::Find,
    ];

    /// What it is called where a name has to cross to something that is
    /// not Rust.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Reader => "Reader",
            Self::Import => "Import",
            Self::Choosing => "Choosing",
            Self::Recent => "Recent",
            Self::Palette => "Palette",
            Self::Contents => "Contents",
            Self::Jobs => "Jobs",
            Self::Help => "Help",
            Self::Messages => "Messages",
            Self::Confirm => "Confirm",
            Self::Settings => "Settings",
            Self::Dictionaries => "Dictionaries",
            Self::DictionaryImport => "DictionaryImport",
            Self::Words => "Words",
            Self::Sheet => "Sheet",
            Self::News => "News",
            Self::NewsAdd => "NewsAdd",
            Self::Sources => "Sources",
            Self::CardList => "CardList",
            Self::Links => "Links",
            Self::Voices => "Voices",
            Self::About => "About",
            Self::Find => "Find",
        }
    }
}

/// When a binding reaches the reader.
///
/// A box typed into holds the keyboard while it stands, so a plain
/// letter has to type into it rather than command the reader; a chord it
/// would not type is free either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Whoever holds the keyboard.
    Always,
    /// Only while one of these holds it, which is what most bindings
    /// mean: a plain letter commands the reader, types into the Open
    /// overlay's fields, and moves through a list, and those are three
    /// keys sharing a spelling rather than one key.
    Any(&'static [Holder]),
}

impl When {
    /// Whether a binding guarded this way reaches `holder`.
    #[must_use]
    pub fn allows(self, holder: Holder) -> bool {
        match self {
            Self::Always => true,
            Self::Any(holders) => holders.contains(&holder),
        }
    }
}

/// One key, and the command line it writes.
#[derive(Debug, Clone, Copy)]
pub struct Binding {
    /// The key itself.
    pub key: Key,
    /// What is held down with it.
    pub held: Held,
    /// The command, written as it would be typed.
    pub line: &'static str,
    /// Who it reaches.
    pub when: When,
    /// Where it stands among the keys a hint bar names, most useful first;
    /// a binding with none is left to the help to name. Two that share a
    /// rank are named as one hint, under the first one's word.
    pub hint: Option<u8>,
}

impl Binding {
    /// The command it runs, and what it asks of it; `None` only for a
    /// line naming no command, which the table's own test refuses.
    #[must_use]
    pub fn command(&self) -> Option<(&'static CommandSpec, Args)> {
        parsed(self.line)
    }

    /// The same binding, named by a hint bar at `rank`.
    const fn hinted(self, rank: u8) -> Self {
        Self {
            hint: Some(rank),
            ..self
        }
    }
}

/// A binding the reader itself answers.
const READING: When = When::Any(&[Holder::Reader]);

/// One the paste box answers.
const EDITING: When = When::Any(&[Holder::Import]);

/// One the books read before answer.
const RECALLING: When = When::Any(&[Holder::Recent]);

/// One the list beside the page answers.
const LISTING: When = When::Any(&[Holder::Contents]);

/// One the jobs answer.
const QUEUEING: When = When::Any(&[Holder::Jobs]);

/// Where a reader stops to look something up: the page, the list beside
/// it, and the jobs.
const LOOKING: When = When::Any(&[Holder::Reader, Holder::Contents, Holder::Jobs]);

/// Where the messages are opened from.
const TOLD: When = When::Any(&[Holder::Reader, Holder::Jobs]);

/// One an overlay's list answers.
const PICKING: When = When::Any(&[
    Holder::Palette,
    Holder::Help,
    Holder::Messages,
    Holder::Dictionaries,
    Holder::Words,
    Holder::News,
    Holder::Sources,
    Holder::CardList,
    Holder::Links,
    Holder::Voices,
    Holder::Find,
]);

/// Where the topmost overlay is closed the one way. The contents are a pane
/// and a question is answered, so each has a command of its own.
const OVERLAID: When = When::Any(&[
    Holder::Import,
    Holder::Palette,
    Holder::Choosing,
    Holder::Recent,
    Holder::Jobs,
    Holder::Help,
    Holder::Messages,
    Holder::Settings,
    Holder::Dictionaries,
    Holder::DictionaryImport,
    Holder::Words,
    Holder::Sheet,
    Holder::News,
    Holder::NewsAdd,
    Holder::Sources,
    Holder::CardList,
    Holder::Links,
    Holder::Voices,
    Holder::About,
    Holder::Find,
]);

/// One the line a command is typed on answers.
const PROMPTING: When = When::Any(&[Holder::Palette]);

/// One the list of voices answers.
const VOICING: When = When::Any(&[Holder::Voices]);

/// One the news answers.
const NEWSING: When = When::Any(&[Holder::News]);

/// One the list of an article's links answers.
const LINKING: When = When::Any(&[Holder::Links]);

/// One the search answers.
const FINDING: When = When::Any(&[Holder::Find]);

/// What the list of saved words is changed in.
const KEEPING: When = When::Any(&[Holder::Words]);

/// What the list of dictionaries is changed in.
const SHELVING: When = When::Any(&[Holder::Dictionaries]);

/// One the question before something that cannot be undone answers.
const CONFIRMING: When = When::Any(&[Holder::Confirm]);

/// One the Settings form answers.
const SETTING: When = When::Any(&[Holder::Settings]);

/// One every panel of the settings overlay answers: its tabs.
const TABBED: When = When::Any(&[
    Holder::Settings,
    Holder::Jobs,
    Holder::Dictionaries,
    Holder::Sources,
    Holder::About,
]);

/// One the list of the card's dictionaries answers.
const CARD_LISTING: When = When::Any(&[Holder::CardList]);

/// One the feeds followed answer.
const SOURCING: When = When::Any(&[Holder::Sources]);

const fn bind(key: Key, line: &'static str, when: When) -> Binding {
    Binding {
        key,
        held: Held::Bare,
        line,
        when,
        hint: None,
    }
}

/// The same, under control.
const fn chord(key: Key, line: &'static str, when: When) -> Binding {
    Binding {
        held: Held::Ctrl,
        ..bind(key, line, when)
    }
}

/// The same, under Alt.
const fn alted(key: Key, line: &'static str, when: When) -> Binding {
    Binding {
        held: Held::Alt,
        ..bind(key, line, when)
    }
}

/// The same, under Shift, which only a named key is held with.
const fn shifted(key: Key, line: &'static str, when: When) -> Binding {
    Binding {
        held: Held::Shift,
        ..bind(key, line, when)
    }
}

const fn letter(key: &'static str) -> Key {
    Key::Character(key)
}

/// The bindings, scanned in order so the first match wins.
///
/// Every key a reader presses is here but those a widget answers itself: a
/// key that moves or acts inside one the framework draws - a list box's or
/// a table's cursor and check, a field's Enter and Tab, a button's Enter -
/// is that widget's. A key here can be given another in `[keys]`, is listed
/// by the help and is hinted from here; a widget's is hinted by hand.
///
/// A chord on a letter is a plain control byte, which every terminal sends
/// and reads the same way. `Ctrl+Enter` is an escape sequence instead, and
/// which one depends on the terminal: the `CSI u` spelling is read where
/// the older `CSI 27;5;13~` that xterm and tmux send by default reaches an
/// app as nothing at all. So the letter is the binding that always works
/// and the chord on Enter is the one that works where it is understood.
pub static BINDINGS: &[Binding] = &[
    // First, so that no key a reader gives another command takes the close
    // from an overlay: of two on one key, the first here keeps it.
    bind(Key::Escape, "overlay-close", OVERLAID),
    chord(letter("c"), "quit", When::Always),
    bind(letter("q"), "quit", READING).hinted(13),
    bind(letter("o"), "book-open", LOOKING).hinted(11),
    bind(letter("u"), "page-open", LOOKING),
    bind(letter("P"), "paste-open", LOOKING),
    bind(letter("r"), "recent-open", LOOKING),
    bind(letter("x"), "recent-remove", RECALLING).hinted(3),
    chord(letter("s"), "import-load", EDITING).hinted(2),
    chord(Key::Enter, "import-load", EDITING),
    bind(Key::PageDown, "page-next", READING).hinted(6),
    bind(Key::PageUp, "page-previous", READING).hinted(6),
    bind(letter("]"), "chapter-next", READING).hinted(7),
    bind(letter("["), "chapter-previous", READING).hinted(7),
    bind(letter("v"), "orientation-toggle", READING).hinted(12),
    bind(letter("c"), "tones-toggle", READING),
    bind(letter("y"), "pinyin-toggle", READING),
    bind(letter("e"), "translation-toggle", READING).hinted(5),
    bind(letter("E"), "retranslate", READING),
    bind(letter("t"), "contents-toggle", READING).hinted(4),
    bind(letter("t"), "contents-close", LISTING).hinted(3),
    bind(Key::Escape, "contents-close", LISTING),
    bind(Key::ArrowUp, "focus-move up", READING).hinted(15),
    bind(Key::ArrowDown, "focus-move down", READING).hinted(15),
    bind(Key::ArrowLeft, "focus-move left", READING).hinted(15),
    bind(Key::ArrowRight, "focus-move right", READING).hinted(15),
    shifted(Key::ArrowUp, "focus-part up", READING).hinted(16),
    shifted(Key::ArrowDown, "focus-part down", READING).hinted(16),
    shifted(Key::ArrowLeft, "focus-part left", READING).hinted(16),
    shifted(Key::ArrowRight, "focus-part right", READING).hinted(16),
    alted(Key::ArrowUp, "focus-stride up", READING).hinted(2),
    alted(Key::ArrowDown, "focus-stride down", READING).hinted(2),
    alted(Key::ArrowLeft, "focus-stride left", READING).hinted(2),
    alted(Key::ArrowRight, "focus-stride right", READING).hinted(2),
    chord(Key::ArrowUp, "chapter-move up", READING),
    chord(Key::ArrowDown, "chapter-move down", READING),
    chord(Key::ArrowLeft, "chapter-move left", READING),
    chord(Key::ArrowRight, "chapter-move right", READING),
    bind(Key::Home, "line-start", READING),
    bind(Key::End, "line-end", READING),
    bind(Key::Enter, "dictionary-toggle", READING).hinted(3),
    bind(Key::Escape, "dictionary-close", READING),
    bind(letter("s"), "word-save", READING).hinted(9),
    bind(letter("p"), "word-speak", READING),
    bind(letter("w"), "words-open", READING),
    bind(letter("n"), "news-open", READING),
    bind(letter("g"), "links-open", READING),
    chord(letter("f"), "find-open", READING),
    bind(Key::Enter, "find-go", FINDING).hinted(3),
    bind(letter("b"), "jump-back", READING),
    bind(Key::Enter, "word-open", KEEPING).hinted(2),
    bind(letter("x"), "word-remove", KEEPING).hinted(3),
    bind(letter("e"), "words-export", KEEPING).hinted(4),
    bind(letter("d"), "dictionary-next", READING),
    bind(letter("D"), "dictionary-previous", READING),
    bind(letter(" "), "playback-toggle", READING).hinted(1),
    bind(letter("a"), "sentence-replay", READING).hinted(10),
    bind(letter("A"), "sentence-loop", READING),
    bind(letter("S"), "sentence-shadow", READING),
    bind(letter("<"), "speed-slower", READING),
    bind(letter(">"), "speed-faster", READING),
    bind(letter("R"), "respeak", READING),
    bind(letter("X"), "cache-clear", READING),
    bind(letter("/"), "palette-open", READING),
    bind(letter(":"), "palette-open", READING),
    bind(Key::F1, "palette-open", When::Always),
    bind(letter("?"), other::HELP_OPEN.name, LOOKING),
    bind(letter("m"), "messages-open", TOLD),
    bind(letter(" "), "dictionary-enable", SHELVING).hinted(2),
    bind(Key::Enter, "dictionary-fetch", SHELVING).hinted(3),
    bind(letter("x"), "dictionary-remove", SHELVING).hinted(4),
    alted(Key::ArrowUp, "dictionary-move up", SHELVING).hinted(5),
    alted(Key::ArrowDown, "dictionary-move down", SHELVING).hinted(5),
    bind(letter("a"), "dictionary-import", SHELVING).hinted(6),
    bind(letter(","), "settings-open", READING),
    bind(letter("z"), "dictionaries-open", LOOKING).hinted(14),
    bind(letter("f"), "fetch", READING),
    bind(letter("s"), "job-start", QUEUEING).hinted(1),
    bind(letter("p"), "job-pause", QUEUEING).hinted(2),
    bind(letter("x"), "job-cancel", QUEUEING).hinted(3),
    alted(Key::ArrowUp, "job-move up", QUEUEING).hinted(5),
    alted(Key::ArrowDown, "job-move down", QUEUEING).hinted(5),
    bind(Key::ArrowUp, "list-previous", PICKING).hinted(1),
    bind(Key::ArrowDown, "list-next", PICKING).hinted(1),
    bind(Key::Tab, "list-next", PROMPTING),
    bind(Key::Enter, "news-read", NEWSING).hinted(3),
    bind(Key::Tab, "news-source", NEWSING).hinted(5),
    bind(letter("r"), "news-refresh", NEWSING).hinted(6),
    bind(letter("x"), "news-remove", NEWSING),
    bind(letter("l"), "later-add", NEWSING).hinted(4),
    bind(letter("l"), "later-add", READING),
    bind(Key::Enter, "links-read", LINKING).hinted(3),
    bind(Key::Enter, "voice-pick", VOICING).hinted(3),
    bind(Key::Enter, "card-dictionary-pick", CARD_LISTING).hinted(3),
    bind(Key::PageDown, "list-page-down", VOICING),
    bind(Key::PageUp, "list-page-up", VOICING),
    bind(Key::Home, "list-first", VOICING),
    bind(Key::End, "list-last", VOICING),
    bind(letter("l"), "links-later", LINKING).hinted(4),
    bind(Key::Tab, "confirm-switch", CONFIRMING).hinted(1),
    bind(Key::ArrowLeft, "confirm-switch", CONFIRMING).hinted(1),
    bind(Key::ArrowRight, "confirm-switch", CONFIRMING).hinted(1),
    bind(Key::ArrowUp, "confirm-switch", CONFIRMING).hinted(1),
    bind(Key::ArrowDown, "confirm-switch", CONFIRMING).hinted(1),
    bind(Key::Escape, "confirm-cancel", CONFIRMING).hinted(3),
    bind(letter("["), "tab-previous", TABBED).hinted(0),
    bind(letter("]"), "tab-next", TABBED).hinted(0),
    bind(letter("1"), "tab-go 1", TABBED),
    bind(letter("2"), "tab-go 2", TABBED),
    bind(letter("3"), "tab-go 3", TABBED),
    bind(letter("4"), "tab-go 4", TABBED),
    bind(letter("5"), "tab-go 5", TABBED),
    bind(letter("a"), "feed-add", SOURCING).hinted(2),
    bind(letter("x"), "feed-remove", SOURCING).hinted(3),
    bind(Key::ArrowUp, "form-previous", SETTING).hinted(1),
    bind(Key::ArrowDown, "form-next", SETTING).hinted(1),
    bind(Key::ArrowLeft, "choice-previous", SETTING).hinted(2),
    bind(Key::ArrowRight, "choice-next", SETTING).hinted(2),
    bind(letter(" "), "form-toggle", SETTING).hinted(3),
    bind(Key::Enter, "form-toggle", SETTING),
    bind(Key::Tab, "form-next", SETTING),
    shifted(Key::Tab, "form-previous", SETTING),
];

/// The bindings as shipped, for a frontend that takes no keys of a
/// reader's own; one that does reads a [`Keymap`](crate::common::keymap::Keymap)
/// built over these instead.
#[must_use]
pub fn bindings() -> &'static [Binding] {
    BINDINGS
}

#[cfg(test)]
mod tests;

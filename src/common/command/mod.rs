//! What a command is: its name, what it needs, and what running it means.
//!
//! Data and plain functions over data, so whether a command may run is
//! decided without a world and a table entry reads as a description
//! rather than as code - which is also what lets two frontends share one
//! vocabulary and bind it to systems of their own.

pub mod argument;
mod context;
mod table;

use std::borrow::Cow;

use rust_i18n::t;

pub use crate::common::command::context::{CommandContext, candidates, no_translator};
pub use crate::common::command::table::{
    IN_A_PAGE, book, commands, find, is_there, other, reading, voice, words,
};

/// One thing the reader can be asked to do.
///
/// What running it means is the frontend's, since each frontend reaches
/// its own state in its own way; everything a reader sees of a command is
/// here.
#[derive(Debug)]
pub struct CommandSpec {
    /// The stable handle, kebab-case and ASCII, which is what a binding
    /// names and what the palette displays.
    pub name: &'static str,
    /// Other tokens that name it, which is where its Chinese spelling
    /// lives: a name has to be typeable without an input method, and a
    /// reader of a Chinese text should not have to leave one.
    pub aliases: &'static [&'static str],
    /// The arguments it takes, in order.
    pub params: &'static [Param],
    /// The reader state it needs before it can run.
    pub requires: Requires,
    /// Whether the palette offers it. A key that only means something
    /// inside an overlay or a form is not: run from the palette, it would
    /// act on nothing.
    pub is_offered: bool,
    /// Where the sheet of commands a finger can tap files it, or `None` for
    /// one the sheet leaves out: one acting on a list's selection or an
    /// open box, which their own buttons carry, or one needing a value the
    /// sheet has no buttons for. One filed here runs from a bare tap, or
    /// takes a page or a scope.
    pub group: Option<Group>,
}

/// The heading the sheet of commands a finger can tap files one under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Moving through the text and how it is shown.
    Reading,
    /// The voice and the queue it reads from.
    Voice,
    /// Looking words up and keeping them, and the English.
    Words,
    /// Bringing a book in and writing one out.
    Book,
    /// Everything else: the help, the settings, leaving.
    Other,
}

impl Group {
    /// Every group, in the order they are listed.
    pub const ALL: [Self; 5] = [
        Self::Reading,
        Self::Voice,
        Self::Words,
        Self::Book,
        Self::Other,
    ];

    /// Its heading, in the reader's language.
    #[must_use]
    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::Reading => t!("group.reading"),
            Self::Voice => t!("group.voice"),
            Self::Words => t!("group.words"),
            Self::Book => t!("group.book"),
            Self::Other => t!("group.other"),
        }
    }
}

impl CommandSpec {
    /// Every token that names this command, its own name first.
    pub fn tokens(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.name).chain(self.aliases.iter().copied())
    }

    /// One sentence, shown beside the command where it is offered, in the
    /// reader's language.
    #[must_use]
    pub fn doc(&self) -> Cow<'static, str> {
        t!(format!("command.{}.doc", self.name))
    }

    /// The word a hint bar names it by beside its key, in the reader's
    /// language: shorter than its doc, since a row holds several.
    #[must_use]
    pub fn hint(&self) -> Cow<'static, str> {
        t!(format!("command.{}.hint", self.name))
    }

    /// Whether `token` names this command exactly.
    #[must_use]
    pub fn is_named(&self, token: &str) -> bool {
        self.tokens().any(|candidate| candidate == token)
    }

    /// Why `args` is not something this command can be asked, if it is not.
    ///
    /// One argument too many and any flag at all, which every command
    /// answers alike. Being short of one it does not judge: what
    /// that means differs per command - a clear with no scope escalates,
    /// a move with no direction refuses - and so does what to say about
    /// it.
    #[must_use]
    pub fn refusal_for(&self, args: &Args) -> Option<String> {
        if let Some(flag) = args.flags.first() {
            return Some(t!("refused.unknown-flag", command = self.name, flag = flag).into_owned());
        }
        if args.count() > self.params.len() {
            return Some(if self.params.is_empty() {
                t!("refused.no-arguments", command = self.name).into_owned()
            } else {
                t!(
                    "refused.usage",
                    command = self.name,
                    signature = self.signature()
                )
                .into_owned()
            });
        }
        None
    }

    /// What the command takes, as a refusal spells it out.
    #[must_use]
    pub fn signature(&self) -> String {
        self.params
            .iter()
            .map(|param| format!("<{}>", param.name))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// What a table of spellings offers, for completing an argument.
///
/// An argument with a fixed vocabulary keeps it as one table of spelling
/// and meaning, beside the type that means it, so what completes an
/// argument and what parses it cannot come to differ.
pub fn spelled<T>(table: &[(&'static str, T)]) -> Vec<&'static str> {
    table.iter().map(|(spelling, _)| *spelling).collect()
}

/// The same, as a phrase naming them, for refusing one that is not there.
pub fn spellings<T>(table: &[(&'static str, T)]) -> String {
    spelled(table).join(&t!("list.separator"))
}

/// What `written` names in `table`, if it names anything.
///
/// Beside the two above because they are the same table read the other way
/// round: what completes an argument and what parses it cannot differ if
/// both are this one list.
pub fn named<T: Copy>(table: &[(&'static str, T)], written: &str) -> Option<T> {
    table
        .iter()
        .find_map(|(spelling, value)| (*spelling == written).then_some(*value))
}

/// The command `line` names, and what it is asked, if it names one.
#[must_use]
pub fn parsed(line: &str) -> Option<(&'static CommandSpec, Args)> {
    let (token, args) = Args::split(line)?;
    Some((find(token)?, args))
}

/// The commands a held key runs again: the ones that move something a
/// step. A toggle is not one whatever key it is given, since held it would
/// flap, and nor is a chapter, each being a load.
const REPEATING: &[&str] = &[
    "focus-move",
    "focus-part",
    "focus-stride",
    "page-next",
    "page-previous",
    "speed-slower",
    "speed-faster",
    "list-next",
    "list-previous",
    "form-next",
    "form-previous",
    "choice-next",
    "choice-previous",
    "job-move",
    "dictionary-move",
];

/// Whether a key held down on `line` runs it again as it repeats.
#[must_use]
pub fn repeats(line: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|name| REPEATING.contains(&name))
}

/// One argument a command takes.
#[derive(Debug)]
pub struct Param {
    /// What it is called where a refusal or a signature names it.
    pub name: &'static str,
    /// What completes it.
    pub source: Source,
}

/// Where an argument's candidates come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Typed rather than picked - a path, an address - so it completes to
    /// nothing, there being no list of them to offer.
    Free,
    /// A page of the open chapter, counted from one, which completes to
    /// nothing either.
    Page,
    /// How much of the cache a clear takes.
    Scope,
    /// Which way the focus moves.
    Direction,
    /// Which way a job moves through the queue.
    Shift,
}

/// The reader state a command needs.
///
/// One thing rather than a set of them, because no command yet wants two
/// and a set would have to say what it means to be short of both. A
/// command needing a second is the compiler's to ask about, at every
/// entry, rather than something to have written ahead of time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Requires {
    /// Runnable whenever the reader is.
    #[default]
    Nothing,
    /// Something is being read, so there are pages and chapters to move
    /// through, even where the open chapter holds only a picture.
    Book,
    /// The open chapter has sentences, so there is a word to act on.
    Text,
    /// The same, or a voice is reading: what holds or moves the voice does it
    /// over a chapter that is only a picture too.
    TextOrReading,
    /// The screen a book is brought in on is showing, so there is a pasted
    /// text to read, or a screen to leave.
    Importing,
    /// A book to translate and a checkpoint to translate it with. Two
    /// things rather than one, because translating a chapter needs both
    /// and a reader short of either should be told which.
    Translation,
    /// A book to speak and a voice to speak it with, for the same reason
    /// and told apart the same way. A frontend that cannot synthesize at
    /// all is one with no voice, so what it does not do is said in words
    /// rather than left as a row that does nothing.
    Speech,
}

/// The arguments a command was asked for.
///
/// One grammar, whether the line was typed into the palette or given on
/// the command line, so the two cannot come to disagree about what an
/// argument is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    positionals: Vec<String>,
    /// The names alone: no command takes a flag, so each is refused.
    flags: Vec<String>,
}

impl Args {
    /// The argument at `index`, if it was given.
    #[must_use]
    pub fn positional(&self, index: usize) -> Option<&str> {
        self.positionals.get(index).map(String::as_str)
    }

    /// How many arguments were given, flags aside.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.positionals.len()
    }

    /// Splits a typed line into the command token and its arguments.
    ///
    /// `None` for a line naming no command at all. Values are separated by
    /// whitespace and nothing else: there is no quoting, so an argument
    /// cannot hold a space, which none of them does. A token beginning
    /// `--` names a flag and takes the token after it as its value.
    #[must_use]
    pub fn split(line: &str) -> Option<(&str, Self)> {
        let mut tokens = line.split_whitespace();
        let command = tokens.next()?;
        let mut args = Self::default();

        while let Some(token) = tokens.next() {
            match token.strip_prefix("--") {
                Some(flag) => {
                    args.flags.push(flag.to_owned());
                    tokens.next();
                }
                None => args.positionals.push(token.to_owned()),
            }
        }

        Some((command, args))
    }
}

/// What running a command came to.
///
/// A refusal is a sentence for whoever asked, which a toast says;
/// everything a command reports otherwise it reports by changing what is
/// on screen. So a command that cannot do what it was asked returns the
/// reason rather than falling silent, which is what a key press does today
/// when the voice is still loading.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use = "an outcome that is dropped is a refusal nobody heard"]
pub enum Outcome {
    /// The command did what it was asked, which includes doing nothing
    /// where nothing was left to do - an arrow at the edge of the text.
    Done,
    /// It could not, and this is why.
    Refused(String),
}

impl Outcome {
    /// A refusal, from anything that can say why.
    pub fn refused(reason: impl Into<String>) -> Self {
        Self::Refused(reason.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::i18n::{self, Locale};

    /// A name here that is no command would be a key that stopped
    /// repeating without anything saying so.
    #[test]
    fn every_repeating_name_is_a_command() {
        for name in REPEATING {
            assert!(find(name).is_some(), "{name} names no command");
        }
    }

    /// A step runs again while its key is held; a toggle would flap and a
    /// chapter is a load, so neither does.
    #[test]
    fn a_step_repeats_and_a_toggle_does_not() {
        assert!(repeats("focus-move up"));
        assert!(repeats("focus-stride right"));
        assert!(!repeats("chapter-move right"));
        assert!(repeats("page-next"));
        assert!(!repeats("playback-toggle"));
        assert!(!repeats("chapter-next"));
        assert!(!repeats(""));
    }

    const SCOPE: &[Param] = &[Param {
        name: "scope",
        source: Source::Scope,
    }];

    fn spec(params: &'static [Param]) -> CommandSpec {
        CommandSpec {
            name: "cache-clear",
            aliases: &["清除語音"],
            params,
            requires: Requires::Nothing,
            is_offered: true,
            group: None,
        }
    }

    fn args(line: &str) -> Args {
        Args::split(line).expect("a command").1
    }

    #[test]
    fn a_command_is_named_by_its_name_and_its_aliases() {
        let spec = spec(&[]);

        assert!(spec.is_named("cache-clear"));
        assert!(spec.is_named("清除語音"));
        assert!(!spec.is_named("cache"));
    }

    #[test]
    fn a_line_splits_into_a_command_and_its_arguments() {
        let (command, args) = Args::split("  cache-clear   all  ").expect("a command");

        assert_eq!(command, "cache-clear");
        assert_eq!(args.positional(0), Some("all"));
        assert_eq!(args.positional(1), None);
        assert_eq!(args.count(), 1);
    }

    /// A flag is not a positional, so one written among the arguments does
    /// not push the others along or count against the arity.
    #[test]
    fn a_flag_takes_the_token_after_it_and_is_not_a_positional() {
        let args = args("page-go --into 3 7");

        assert_eq!(args.positional(0), Some("7"));
        assert_eq!(args.count(), 1);
    }

    #[test]
    fn a_blank_line_names_no_command() {
        assert!(Args::split("").is_none());
        assert!(Args::split("   ").is_none());
    }

    #[test]
    fn a_command_that_takes_no_argument_refuses_one() {
        i18n::set(Locale::ZhHant);
        let refusal = spec(&[]).refusal_for(&args("cache-clear all"));

        assert_eq!(refusal.as_deref(), Some("「cache-clear」不需要參數"));
    }

    /// A refusal for the wrong number of arguments says what the right
    /// one looks like, that being the whole of what the reader needs.
    #[test]
    fn a_command_given_too_many_arguments_is_shown_its_signature() {
        i18n::set(Locale::ZhHant);
        let refusal = spec(SCOPE).refusal_for(&args("cache-clear all text"));

        assert_eq!(
            refusal.as_deref(),
            Some("「cache-clear」用法：cache-clear <scope>")
        );
    }

    /// An argument short is not a refusal here: what a missing one means
    /// is the command's own, and every one of them has a default.
    #[test]
    fn a_command_asked_for_what_it_takes_is_not_refused() {
        assert_eq!(spec(SCOPE).refusal_for(&args("cache-clear all")), None);
        assert_eq!(spec(SCOPE).refusal_for(&args("cache-clear")), None);
    }

    #[test]
    fn a_flag_is_refused_by_name() {
        i18n::set(Locale::ZhHant);
        let refusal = spec(SCOPE).refusal_for(&args("cache-clear --nonesuch all"));

        assert_eq!(
            refusal.as_deref(),
            Some("「cache-clear」無此選項：--nonesuch")
        );
    }

    #[test]
    fn what_a_command_takes_reads_as_a_signature() {
        assert_eq!(spec(SCOPE).signature(), "<scope>");
        assert_eq!(spec(&[]).signature(), "");
    }
}

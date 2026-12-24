//! What the palette is currently offering.
//!
//! Two modes, and this is the only place they differ: while the line's
//! first token names a command that takes an argument, the rest of the line
//! filters that argument's values instead of the command table.

use crate::common::command::{COMMANDS, CommandContext, CommandSpec, Param, candidates, find};
use crate::common::matching::Fuzzy;

/// One row the palette offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// What is written on the row.
    pub label: String,
    /// One sentence about it, or the command's own doc while an argument
    /// is being picked.
    pub doc: String,
    /// The whole line this row means, which running it submits.
    pub line: String,
    /// Whether running it would do anything, or only say why not.
    pub is_available: bool,
    /// Whether the line is not finished: a command that takes an argument
    /// and has not been given one is completed rather than run.
    pub wants_an_argument: bool,
}

/// The rows a line offers, best first.
///
/// The pure half of the palette: what is offered depends on the line, the
/// command table, and what the reader holds, and on nothing a frontend
/// keeps.
#[must_use]
pub fn suggestions_for(fuzzy: &mut Fuzzy, context: &CommandContext, line: &str) -> Vec<Suggestion> {
    match argument_being_written(line) {
        Some((token, command, param, written)) => values(fuzzy, token, command, param, written),
        None => commands(fuzzy, context, line),
    }
}

/// The command whose argument the line is in the middle of, and the
/// argument it is, if it is in the middle of one.
///
/// A trailing space is what says the token before it is finished, so
/// `page-go` still offers commands and `page-go ` offers pages.
fn argument_being_written(
    line: &str,
) -> Option<(&str, &'static CommandSpec, &'static Param, &str)> {
    let (token, rest) = line.split_once(char::is_whitespace)?;
    let command = find(token)?;
    let param = command.params.first()?;
    Some((token, command, param, rest.trim_start()))
}

/// The commands themselves, ranked by name and by alias alike so that
/// either script finds a command.
fn commands(fuzzy: &mut Fuzzy, context: &CommandContext, query: &str) -> Vec<Suggestion> {
    let spelled: Vec<(&'static str, usize)> = COMMANDS
        .iter()
        .enumerate()
        .filter(|(_, spec)| spec.is_offered)
        .flat_map(|(at, spec)| spec.tokens().map(move |token| (token, at)))
        .collect();
    let tokens: Vec<&str> = spelled.iter().map(|(token, _)| *token).collect();

    let mut offered = Vec::new();
    fuzzy
        .rank(query, &tokens)
        .into_iter()
        .filter_map(|ranked| {
            let (token, at) = spelled[ranked];
            // A command found by its alias is still the one command, so
            // whichever spelling ranked first is the row it gets.
            if offered.contains(&at) {
                return None;
            }
            offered.push(at);
            Some(row(token, &COMMANDS[at], context))
        })
        .collect()
}

/// One command's row, labelled by the spelling that found it and by what
/// it takes.
fn row(token: &str, spec: &'static CommandSpec, context: &CommandContext) -> Suggestion {
    let signature = spec.signature();
    Suggestion {
        label: if signature.is_empty() {
            token.to_owned()
        } else {
            format!("{token} {signature}")
        },
        doc: spec.doc().into_owned(),
        line: token.to_owned(),
        is_available: context.unmet(spec.requires).is_none(),
        wants_an_argument: !spec.params.is_empty(),
    }
}

/// What the argument may be, for a command being given one.
fn values(
    fuzzy: &mut Fuzzy,
    token: &str,
    command: &'static CommandSpec,
    param: &'static Param,
    written: &str,
) -> Vec<Suggestion> {
    let offered = candidates(param.source);
    let doc = command.doc();
    fuzzy
        .rank(written, &offered)
        .into_iter()
        .map(|at| {
            let line = format!("{token} {}", offered[at]);
            Suggestion {
                label: line.clone(),
                doc: doc.to_string(),
                line,
                is_available: true,
                wants_an_argument: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::command::other;

    fn labels(line: &str) -> Vec<String> {
        let context = CommandContext {
            has_translator: true,
            is_open: true,
            has_text: true,
            is_reading: false,
            is_importing: false,
            has_voice: true,
        };
        suggestions_for(&mut Fuzzy::default(), &context, line)
            .into_iter()
            .map(|row| row.label)
            .collect()
    }

    /// The palette is already open, so offering the command that opens it
    /// would be one row of every list that never does anything.
    #[test]
    fn an_empty_line_offers_every_command_but_the_one_that_opened_it() {
        let offered = labels("");

        let offerable = COMMANDS.iter().filter(|spec| spec.is_offered).count();
        assert_eq!(offered.len(), offerable);
        assert!(
            !offered
                .iter()
                .any(|label| label.starts_with(other::PALETTE_OPEN.name))
        );
    }

    /// A key an overlay answers for itself would act on nothing from the
    /// palette, so it is left out even when it is typed whole - and is
    /// still a command, for a binding to name.
    #[test]
    fn a_command_only_an_overlay_answers_is_not_offered() {
        assert_eq!(labels("list-next"), [] as [String; 0]);
        assert_eq!(labels("form-toggle"), [] as [String; 0]);
        assert!(find("list-next").is_some());
    }

    #[test]
    fn a_command_is_found_by_its_name_and_by_its_chinese_spelling() {
        assert_eq!(labels("quit"), ["quit"]);
        assert_eq!(labels("離開"), ["離開"]);
    }

    #[test]
    fn a_command_that_takes_an_argument_shows_what_it_takes() {
        assert_eq!(labels("page-go"), ["page-go <page>"]);
    }

    /// The space after the command is what says the name is finished, and
    /// from there the line is filtering the argument instead.
    #[test]
    fn a_finished_command_name_offers_its_arguments() {
        assert_eq!(
            labels("cache-clear "),
            ["cache-clear text", "cache-clear all"]
        );
        assert_eq!(labels("cache-clear a"), ["cache-clear all"]);
    }

    /// An argument with no list to offer says so by offering nothing,
    /// rather than by offering something that is not a page number.
    #[test]
    fn an_argument_that_is_typed_offers_nothing() {
        assert_eq!(labels("page-go "), [] as [String; 0]);
    }

    #[test]
    fn a_command_the_reader_cannot_run_is_offered_and_marked() {
        let mut fuzzy = Fuzzy::default();
        let bare = CommandContext::default();

        let offered = commands(&mut fuzzy, &bare, "page-go");

        assert_eq!(offered.len(), 1);
        assert!(!offered[0].is_available, "a text it has not got");
    }
}

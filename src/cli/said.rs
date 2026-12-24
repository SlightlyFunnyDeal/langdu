//! What clap says for itself, its help's headings and its errors, in the
//! reader's language: clap has no catalogue, so its words are replaced.

use std::ffi::OsString;

use clap::builder::PossibleValue;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::parser::ValueSource;
use clap::{Arg, Command, CommandFactory, FromArgMatches};
use rust_i18n::t;

use crate::cli::Cli;

/// Parses `line`, or prints what clap answers it with and exits: the help,
/// the version, or why the line is refused.
pub fn parse(line: Vec<OsString>) -> Cli {
    parsed(line).unwrap_or_else(|error| {
        let Some(why) = worded(&error) else {
            error.exit()
        };
        eprintln!("{why}");
        // Here rather than by `main`, which exits with 1 for any failure.
        std::process::exit(error.exit_code())
    })
}

fn parsed(line: Vec<OsString>) -> Result<Cli, clap::Error> {
    let mut command = said(Cli::command());
    let mut matches = command.try_get_matches_from_mut(line)?;
    if let Some(name) = matches.subcommand_name()
        && let Some(arg) = command.get_arguments().find(|arg| {
            matches.value_source(arg.get_id().as_str()) == Some(ValueSource::CommandLine)
        })
    {
        return Err(before_command(arg, name));
    }
    Cli::from_arg_matches_mut(&mut matches)
}

/// The refusal of `arg`, the reader's own, given ahead of the subcommand
/// `name`. Clap's `args_conflicts_with_subcommands` would take the name for
/// a book instead.
fn before_command(arg: &Arg, name: &str) -> clap::Error {
    let mut error = clap::Error::new(ErrorKind::ArgumentConflict);
    error.insert(
        ContextKind::InvalidArg,
        ContextValue::String(arg.to_string()),
    );
    error.insert(
        ContextKind::InvalidSubcommand,
        ContextValue::String(name.to_owned()),
    );
    error
}

/// `command` with clap's own words in its help said in the reader's
/// language, and in each of its subcommands' help.
pub(super) fn said(mut command: Command) -> Command {
    // Clap adds its `help` and `version` as it builds, so they are there to
    // be reworded only after.
    command.build();
    reworded(command)
}

fn reworded(command: Command) -> Command {
    let template = format!(
        "{{about-with-newline}}\n{} {{usage}}\n\n{{all-args}}",
        t!("cli.usage")
    );
    command
        .help_template(template)
        .subcommand_help_heading(t!("cli.heading.commands").into_owned())
        .mut_args(reworded_arg)
        .mut_subcommands(|command| {
            let command = if command.get_name() == "help" {
                command.about(t!("cli.help.about").into_owned())
            } else {
                command
            };
            reworded(command)
        })
}

fn reworded_arg(arg: Arg) -> Arg {
    let arg = match arg.get_id().as_str() {
        // Clap gives this one a long help of its own.
        "help" => arg
            .help(t!("cli.help.help").into_owned())
            .long_help(t!("cli.help.help").into_owned()),
        "version" => arg.help(t!("cli.version.help").into_owned()),
        _ => with_values(arg),
    };
    let heading = if arg.is_positional() {
        t!("cli.heading.arguments")
    } else {
        t!("cli.heading.options")
    };
    arg.help_heading(heading.into_owned())
}

/// `arg` with the values it takes listed in its help, in place of clap's
/// list: their names, and in the long help what each is.
fn with_values(arg: Arg) -> Arg {
    let mut values = arg.get_possible_values();
    values.retain(|value| !value.is_hide_set());
    if values.is_empty() {
        return arg;
    }
    let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
    let names: Vec<&str> = values.iter().map(PossibleValue::get_name).collect();
    let short = t!("cli.values.after", help = help, values = names.join(", ")).into_owned();
    let each: Option<Vec<String>> = values
        .iter()
        .map(|value| Some(format!("- {}: {}", value.get_name(), value.get_help()?)))
        .collect();
    let arg = arg.hide_possible_values(true).help(short);
    match each {
        Some(each) => {
            let heading = t!("cli.values.heading");
            arg.long_help(format!("{help}\n\n{heading}\n{}", each.join("\n")))
        }
        None => arg,
    }
}

/// What `error` says, in the reader's language, or nothing for what is
/// clap's to print: the help and the version, and a kind of error no line of
/// this command produces.
fn worded(error: &clap::Error) -> Option<String> {
    let mut said = t!("cli.error.said", why = reason(error)?).into_owned();
    let similar = [
        ContextKind::SuggestedArg,
        ContextKind::SuggestedSubcommand,
        ContextKind::SuggestedValue,
    ];
    for name in similar.into_iter().filter_map(|kind| named(error, kind)) {
        said = format!("{said}\n\n  {}", t!("cli.error.similar", name = name));
    }
    if let Some(ContextValue::StyledStr(usage)) = error.get(ContextKind::Usage) {
        let usage = usage.to_string();
        let line = usage.strip_prefix("Usage:").unwrap_or(&usage);
        said = format!("{said}\n\n{}{line}", t!("cli.usage"));
    }
    Some(format!("{said}\n\n{}", t!("cli.error.more")))
}

/// Why clap refused the line, or nothing for a kind that is not worded.
fn reason(error: &clap::Error) -> Option<String> {
    let arg = named(error, ContextKind::InvalidArg);
    let command = named(error, ContextKind::InvalidSubcommand);
    let value = named(error, ContextKind::InvalidValue);
    let said = match error.kind() {
        ErrorKind::UnknownArgument => {
            let arg = arg?;
            if arg.starts_with('-') {
                t!("cli.error.unknown", arg = arg)
            } else {
                t!("cli.error.extra", arg = arg)
            }
        }
        ErrorKind::InvalidValue | ErrorKind::ValueValidation if value.as_deref() == Some("") => {
            t!("cli.error.no-value", arg = arg?)
        }
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            t!("cli.error.invalid", value = value?, arg = arg?)
        }
        ErrorKind::TooManyValues => t!("cli.error.unexpected", value = value?, arg = arg?),
        ErrorKind::InvalidSubcommand => t!("cli.error.unknown-command", command = command?),
        ErrorKind::MissingSubcommand => t!("cli.error.no-command", command = command?),
        ErrorKind::MissingRequiredArgument => t!("cli.error.missing", arg = arg?),
        ErrorKind::ArgumentConflict if command.is_some() => {
            t!("cli.error.before-command", arg = arg?, command = command?)
        }
        ErrorKind::ArgumentConflict => {
            let (one, others) = (arg?, named(error, ContextKind::PriorArg)?);
            if one == others {
                t!("cli.error.twice", arg = one)
            } else {
                t!("cli.error.conflict", arg = one, others = others)
            }
        }
        _ => return None,
    };
    let taken = if let Some(values) = named(error, ContextKind::ValidValue) {
        t!("cli.error.values", values = values)
    } else if let Some(commands) = named(error, ContextKind::ValidSubcommand) {
        t!("cli.error.commands", commands = commands)
    } else {
        return Some(said.into_owned());
    };
    Some(format!("{said}\n  {taken}"))
}

/// What `error` names of `kind`, several parted by commas.
fn named(error: &clap::Error, kind: ContextKind) -> Option<String> {
    match error.get(kind)? {
        ContextValue::String(name) => Some(name.clone()),
        ContextValue::Strings(names) if !names.is_empty() => Some(names.join(", ")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::i18n::{self, Locale};
    use crate::test_process::in_own_process;

    /// What clap answers `words` with, in place of parsing them.
    fn answered(words: &[&str]) -> clap::Error {
        let line = ["langdu"].iter().chain(words).map(OsString::from).collect();
        parsed(line).expect_err("clap answers for itself")
    }

    /// Runs `body` with the program speaking Traditional Chinese, in a
    /// process of its own: the locale is one for the whole process.
    fn in_chinese(test: &str, body: fn()) {
        in_own_process(&format!("cli::said::tests::{test}"), || {
            i18n::set(Locale::ZhHant);
            body();
        });
    }

    #[test]
    fn the_help_holds_none_of_claps_english() {
        in_chinese("the_help_holds_none_of_claps_english", || {
            for words in [
                &["--help"][..],
                &["-h"],
                &["export", "--help"],
                &["fetch", "-h"],
                &["dict", "import", "--help"],
                &["completions", "--help"],
                &["help", "export"],
                &["help", "help"],
                &["dict"],
            ] {
                let help = answered(words).render().to_string();
                for english in [
                    "Usage",
                    "Commands",
                    "Arguments",
                    "Options",
                    "ossible values",
                    "Print",
                ] {
                    assert!(!help.contains(english), "{words:?} {english}: {help}");
                }
                assert!(help.contains("用法："), "{words:?}: {help}");
                assert!(help.contains("印出說明"), "{words:?}: {help}");
            }
        });
    }

    /// The names a flag takes are in both helps, and what each is in the
    /// long one.
    #[test]
    fn the_help_lists_the_values_a_flag_takes() {
        in_chinese("the_help_lists_the_values_a_flag_takes", || {
            let short = answered(&["-h"]).render().to_string();
            assert!(short.contains("［可用的值：auto, en, zh-Hant］"), "{short}");
            let asked = answered(&["--help"]);
            assert_eq!(asked.exit_code(), 0);
            let long = asked.render().to_string();
            assert!(long.contains("- zh-Hant: 繁體中文"), "{long}");
        });
    }

    /// Each kind of error a line can be refused with, by what it names.
    #[test]
    fn an_error_is_said_without_claps_english() {
        in_chinese("an_error_is_said_without_claps_english", || {
            for (words, said) in [
                (&["--nope"][..], "沒有 --nope 這個選項"),
                (&["--voise", "kokoro"], "是不是 --voice"),
                (&["--voice", "zz"], "［可用的值：qwen3, kokoro, primetts］"),
                (&["--voice"], "--voice <VOICE> 後面要有值"),
                (&["--batch", "0"], "--batch <BATCH> 不能是「0」"),
                (&["--cpu=1"], "--cpu 後面不能有「1」"),
                (&["dict", "nope"], "沒有 nope 這個命令"),
                (&["dict", "--lang", "en"], "［可用的命令：import, help］"),
                (&["export"], "少了 <BOOK>"),
                (&["a.epub", "b.epub"], "多了 b.epub"),
                (&["--touch", "fetch"], "--touch 不能放在 fetch 前面"),
                (
                    &["--voice", "kokoro", "export", "b.epub"],
                    "--voice <VOICE> 不能放在 export 前面",
                ),
                (
                    &["b.epub", "export", "b.epub"],
                    "[BOOK] 不能放在 export 前面",
                ),
                (
                    &["--voice", "kokoro", "--voice", "qwen3"],
                    "--voice <VOICE> 只能用一次",
                ),
            ] {
                let error = answered(words);
                assert_eq!(error.exit_code(), 2, "{words:?}");
                let why = worded(&error).expect("a refusal is worded");
                assert!(why.contains(said), "{words:?}: {why}");
                assert!(why.starts_with("錯誤："), "{words:?}: {why}");
                assert!(why.ends_with("說明請見 --help。"), "{words:?}: {why}");
                for english in ["error:", "Usage:", "tip:", "possible values", "For more"] {
                    assert!(!why.contains(english), "{words:?} {english}: {why}");
                }
            }
        });
    }
}

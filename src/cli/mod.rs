//! The `langdu` command.
//!
//! The parser lives here alone, and what it settles is handed over as plain
//! settings.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the command line's output is what it prints"
)]

mod merge;
mod said;
mod window;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::client::export::headless::Progress;
use crate::client::fetch::{Fetchable, Fetched, fetch_shelved};
use crate::client::paths::{config_dir, data_dir, state_dir};
use crate::client::settings::{self, CONFIG_FILE, Settings};
use crate::client::shelf::{self, dictionaries_dir};
use crate::client::voice::VoiceKind;
use crate::common::i18n::Locale;
use crate::ui::TuiSettings;
use clap::builder::PossibleValue;
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use rust_i18n::t;

#[derive(Debug, Parser)]
#[command(
    version,
    about = t!("cli.about").into_owned(),
    // Clap would offer the book and a subcommand together, which `said`
    // refuses.
    override_usage = "langdu [OPTIONS] [BOOK]\n       langdu <COMMAND>"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// The reader, when no subcommand is named.
    #[command(flatten)]
    reader: TuiArgs,

    // Last, since the help's headings come in the order of the fields and
    // the book's is to be the first.
    #[arg(long, global = true, value_enum, help = t!("cli.lang.help").into_owned())]
    #[expect(
        dead_code,
        reason = "`run` takes the flag off the line first: what is left here is refused"
    )]
    lang: Option<Lang>,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(about = t!("cli.tui.about").into_owned())]
    Tui(TuiArgs),
    #[command(about = t!("cli.desktop.about").into_owned())]
    Desktop(TuiArgs),
    #[command(about = t!("cli.export.about").into_owned())]
    Export(ExportArgs),
    #[command(about = t!("cli.fetch.about").into_owned())]
    Fetch(FetchArgs),
    #[command(about = t!("cli.dict.about").into_owned())]
    Dict(DictArgs),
    #[command(about = t!("cli.completions.about").into_owned())]
    Completions {
        #[arg(help = t!("cli.completions.shell.help").into_owned())]
        shell: Shell,
    },
    #[command(about = t!("cli.man.about").into_owned())]
    Man,
}

#[derive(Debug, Args)]
struct DictArgs {
    #[command(subcommand)]
    action: DictAction,
}

#[derive(Debug, Subcommand)]
enum DictAction {
    #[command(about = t!("cli.dict.import.about").into_owned())]
    Import {
        #[arg(required = true, help = t!("cli.dict.import.files.help").into_owned())]
        files: Vec<PathBuf>,
        #[arg(long, help = t!("cli.dict.import.name.help").into_owned())]
        name: Option<String>,
    },
}

#[derive(Debug, Args)]
struct FetchArgs {
    #[arg(value_enum, help = t!("cli.fetch.what.help").into_owned())]
    what: Vec<Fetchable>,
}

/// What `langdu fetch` can be asked for: the pieces the reader offers, by
/// the names and help they have there.
impl ValueEnum for Fetchable {
    fn value_variants<'a>() -> &'a [Self] {
        &Self::ALL
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        // Taken but not offered where the window has its fonts built in.
        let is_needless = *self == Self::Fonts && cfg!(built_in_faces);
        Some(
            PossibleValue::new(self.name())
                .help(self.about())
                .hide(is_needless),
        )
    }
}

/// The languages as the command line spells them: the settings' own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Lang {
    #[value(help = t!("cli.lang.auto").into_owned())]
    Auto,
    #[value(help = t!("cli.lang.en").into_owned())]
    En,
    #[value(name = "zh-Hant", help = t!("cli.lang.zh-hant").into_owned())]
    ZhHant,
}

/// Where the reader is opened.
#[derive(Debug, Clone, Copy)]
enum Frontend {
    Terminal,
    Window,
}

impl Frontend {
    fn read(self, settings: &TuiSettings) -> ExitCode {
        match self {
            Self::Terminal => crate::ui::run(settings),
            Self::Window => window::fetch_fonts().and_then(|()| {
                crate::client::card::leave_asleep(&settings.settings);
                crate::ui::run_desktop(settings)
            }),
        }
        .unwrap_or_else(|message| {
            eprintln!("{message}");
            ExitCode::FAILURE
        })
    }
}

/// What a bare `langdu fetch` fetches: what a first reading needs.
const FIRST_RUN: [Fetchable; 2] = [Fetchable::Kokoro, Fetchable::Recordings];

#[derive(Debug, Args)]
struct TuiArgs {
    #[arg(help = t!("cli.book.help").into_owned())]
    book: Option<PathBuf>,

    #[arg(long, value_parser = from_here, help = t!("cli.dictionary.help").into_owned())]
    dictionary: Option<PathBuf>,

    #[command(flatten)]
    voice: VoiceArgs,

    #[arg(long, help = t!("cli.no-cache.help").into_owned())]
    no_cache: bool,

    #[arg(long, help = t!("cli.no-auto-queue.help").into_owned())]
    no_auto_queue: bool,

    #[arg(long, help = t!("cli.touch.help").into_owned())]
    touch: bool,
}

#[derive(Debug, Args)]
struct ExportArgs {
    #[arg(help = t!("cli.export.book.help").into_owned())]
    book: PathBuf,

    #[arg(help = t!("cli.export.to.help").into_owned())]
    to: Option<PathBuf>,

    #[arg(long, value_parser = from_here, help = t!("cli.dictionary.help").into_owned())]
    dictionary: Option<PathBuf>,

    #[command(flatten)]
    voice: VoiceArgs,

    #[arg(long, help = t!("cli.export.translate.help").into_owned())]
    translate: bool,
}

/// A path on the command line, from where it is run: a relative path in
/// the settings is in the data directory, so one given here is made whole
/// before it joins them.
fn from_here(text: &str) -> Result<PathBuf, String> {
    std::path::absolute(text).map_err(|error| error.to_string())
}

/// What reads aloud, which the reader and an export are told the same way.
#[derive(Debug, Args)]
struct VoiceArgs {
    #[arg(long, value_enum, help = t!("cli.voice.help").into_owned())]
    voice: Option<Voice>,

    #[arg(long, value_parser = from_here, help = t!("cli.models.help").into_owned())]
    models: Option<PathBuf>,

    #[arg(long, value_parser = from_here, help = t!("cli.translator.help").into_owned())]
    translator: Option<PathBuf>,

    #[arg(long, help = t!("cli.speaker.help").into_owned())]
    speaker: Option<String>,

    #[arg(long, overrides_with = "no_cpu", help = t!("cli.cpu.help").into_owned())]
    cpu: bool,

    #[arg(long, overrides_with = "cpu", help = t!("cli.no-cpu.help").into_owned())]
    no_cpu: bool,

    #[arg(
        long,
        value_parser = clap::value_parser!(u16).range(1..),
        help = t!("cli.batch.help").into_owned()
    )]
    batch: Option<u16>,
}

/// The voices as the command line spells them: the client's own, which
/// knows nothing of a parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Voice {
    #[value(help = t!("cli.voice.qwen3").into_owned())]
    Qwen3,
    #[value(help = t!("cli.voice.kokoro").into_owned())]
    Kokoro,
    #[value(help = t!("cli.voice.primetts").into_owned())]
    Primetts,
}

impl From<Voice> for VoiceKind {
    fn from(voice: Voice) -> Self {
        match voice {
            Voice::Qwen3 => Self::Qwen3,
            Voice::Kokoro => Self::Kokoro,
            Voice::Primetts => Self::PrimeTts,
        }
    }
}

/// Runs the `langdu` command on the process's arguments: the reader, or the
/// subcommand they name.
pub fn run() -> ExitCode {
    crate::client::device::keep_graphics_cache();
    let file = config_dir().join(CONFIG_FILE);
    let (mut kept, unread) = settings::read(&file);
    let mut line: Vec<OsString> = std::env::args_os().collect();
    let system = Locale::from_tag(&sys_locale::get_locale().unwrap_or_default());
    // Before the parser, whose help and errors are said in it too: so the
    // flag is taken ahead of it, and the file read before either.
    while let Some(language) = merge::take_lang(&mut line) {
        kept.language = language;
    }
    crate::common::i18n::set(kept.language.locale(system));
    let cli = said::parse(line);
    let unread: Vec<String> = unread
        .iter()
        .map(|why| why.message().into_owned())
        .collect();
    // A fetch prints all it does; the reader and an export keep a log,
    // opened before the terminal is taken so a session with nowhere to
    // write says so where it can still be read.
    if matches!(
        cli.command,
        None | Some(Command::Tui(_) | Command::Desktop(_) | Command::Export(_))
    ) {
        open_log();
    }
    let (frontend, reader) = match cli.command {
        Some(Command::Tui(reader)) => (Frontend::Terminal, reader),
        Some(Command::Desktop(reader)) => (Frontend::Window, reader),
        // A line naming no subcommand reads in the terminal it was typed in.
        None => (Frontend::Terminal, cli.reader),
        Some(Command::Export(export)) => {
            print_unread(&unread);
            return exported(&export.over(kept));
        }
        Some(Command::Fetch(fetch)) => {
            print_unread(&unread);
            return fetched(&fetch.what, &kept, &file);
        }
        Some(Command::Dict(dict)) => {
            print_unread(&unread);
            return imported(dict.action, &kept, &file);
        }
        Some(Command::Completions { shell }) => return complete(shell, &mut io::stdout()),
        Some(Command::Man) => return manual(&mut io::stdout()),
    };
    let (settings, batch) = reader.over(kept);
    let settings = TuiSettings {
        book: reader.book,
        settings,
        batch,
        no_cache: reader.no_cache,
        settings_file: Some(file),
        unread,
        system_locale: system,
    };
    frontend.read(&settings)
}

/// Writes the command line's completions for `shell` to `out`.
///
/// # Panics
///
/// If `out` cannot be written to, as `clap_complete::generate` does.
fn complete(shell: Shell, out: &mut impl Write) -> ExitCode {
    clap_complete::generate(shell, &mut Cli::command(), "langdu", out);
    ExitCode::SUCCESS
}

/// Writes the command line's man page, in roff, to `out`, or says why it
/// could not.
fn manual(out: &mut impl Write) -> ExitCode {
    match clap_mangen::Man::new(Cli::command()).render(out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// What of the settings file did not read, where a command with no screen
/// says it.
fn print_unread(unread: &[String]) {
    for why in unread {
        eprintln!("{why}");
    }
}

fn open_log() {
    if let Err(why) = crate::client::log::open(&state_dir()) {
        eprintln!("{}", t!("cli.no-log", error = why));
    }
}

/// Fetches what was asked for, or what a first reading needs, into the data
/// directory, and puts a fetched dictionary on the shelf in
/// `config`. A failure is said and the rest still fetched; the exit says
/// whether anything failed.
fn fetched(what: &[Fetchable], settings: &Settings, config: &Path) -> ExitCode {
    let asked = if what.is_empty() {
        &FIRST_RUN[..]
    } else {
        what
    };
    let root = data_dir();
    let mut say = |done: Fetched| {
        if let Some(said) = done.message() {
            println!("{said}");
        }
    };
    let mut shelf = settings.dictionaries.clone();
    let mut is_failed = false;
    for &wanted in asked {
        let fetched = fetch_shelved(wanted, &root, &mut shelf, config, &mut say);
        if let Err(why) = fetched {
            eprintln!("{why}");
            is_failed = true;
        }
    }
    if is_failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Imports a dictionary into the data directory and lists it in the
/// settings file at `config`, saying where it went.
fn imported(action: DictAction, settings: &Settings, config: &Path) -> ExitCode {
    let DictAction::Import { files, name } = action;
    match shelf::import(
        &files,
        name.as_deref(),
        settings,
        config,
        &dictionaries_dir(),
    ) {
        Ok(added) => {
            println!("{}", added.message());
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// Speaks a book into the cache and writes it out, saying how it goes, and
/// fails if the voice, a chapter's translation, or the writing did.
///
/// Progress is the command's output, on stdout.
fn exported(settings: &crate::client::export::headless::ExportSettings) -> ExitCode {
    let told = |progress: Progress| match progress {
        Progress::Finished(title) => println!("{}", t!("cli.export.finished", title = title)),
        Progress::Failed(title) => println!("{}", t!("cli.export.failed", title = title)),
        Progress::Trouble(why) => println!("{}", t!("cli.export.trouble", why = why)),
    };
    match crate::client::export::headless::run(settings, told) {
        Ok(exported) => {
            println!(
                "{}",
                crate::client::export::done_message(&exported.to, &exported.written)
            );
            if exported.failed.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;

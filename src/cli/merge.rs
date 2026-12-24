//! Which setting is in force where the command line and the settings file
//! both say something: a flag given over the file, and the file over the
//! defaults it already stands in for.

use std::ffi::OsString;
use std::path::Path;

use crate::client::export::headless::ExportSettings;
use crate::client::settings::{Language, Setting, Settings};

use crate::cli::{ExportArgs, TuiArgs, VoiceArgs};

/// The flag a language is asked for with.
const LANG_FLAG: &str = "--lang";

/// What ends the flags, after which nothing is one.
const END_OF_FLAGS: &str = "--";

/// Takes `--lang` and its value off `line`, answering with the language it
/// names, before the parser runs: what the parser says is said in it, and it
/// may come before a subcommand, where every other flag is refused. A
/// spelling that names no language is left on the line for the parser to
/// refuse.
pub fn take_lang(line: &mut Vec<OsString>) -> Option<Language> {
    let at = 1 + line
        .iter()
        .skip(1)
        .map(|word| word.to_str().unwrap_or_default())
        .take_while(|word| *word != END_OF_FLAGS)
        .position(|word| word.split('=').next() == Some(LANG_FLAG))?;
    let (named, taken) = match line[at].to_str()?.split_once('=') {
        Some((_, joined)) => (joined, 1),
        None => (line.get(at + 1)?.to_str()?, 2),
    };
    let language = Language::named(named)?;
    line.drain(at..at + taken);
    Some(language)
}

impl VoiceArgs {
    /// `settings`, with what these flags and `dictionary` say in place of
    /// what it does, and the batch asked for.
    ///
    /// A voice named apart from the file's leaves the file's speaker and
    /// directory behind: they were the other voice's.
    fn over(&self, dictionary: Option<&Path>, mut settings: Settings) -> (Settings, Option<u16>) {
        if let Some(voice) = self.voice {
            settings.apply(&Setting::Voice(voice.into()));
        }
        settings.models = self.models.clone().or(settings.models);
        settings.speaker = self.speaker.clone().or(settings.speaker);
        if let Some(translator) = &self.translator {
            settings.translator.clone_from(translator);
        }
        if let Some(dictionary) = dictionary {
            settings.dictionary = Some(dictionary.to_owned());
        }
        settings.cpu = (settings.cpu || self.cpu) && !self.no_cpu;
        (settings, self.batch)
    }
}

impl TuiArgs {
    /// The reader's settings, from these flags over `settings`, and the
    /// batch asked for; the book and the cache are read off the flags.
    pub fn over(&self, settings: Settings) -> (Settings, Option<u16>) {
        let (mut settings, batch) = self.voice.over(self.dictionary.as_deref(), settings);
        settings.auto_queue &= !self.no_auto_queue;
        settings.touch |= self.touch;
        (settings, batch)
    }
}

impl ExportArgs {
    /// The export, from these flags over `settings`.
    pub fn over(self, settings: Settings) -> ExportSettings {
        let (settings, batch) = self.voice.over(self.dictionary.as_deref(), settings);
        ExportSettings {
            book: self.book,
            to: self.to,
            voice: settings.voice_settings(batch),
            dictionary: settings.dictionary,
            dictionaries: settings.dictionaries,
            translate: self.translate,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::client::settings::ThemeName;
    use crate::client::voice::VoiceKind;
    use clap::Parser;

    use super::*;
    use crate::cli::{Cli, Command};

    fn line(words: &[&str]) -> Vec<OsString> {
        ["langdu"].iter().chain(words).map(OsString::from).collect()
    }

    fn reader(words: &[&str]) -> TuiArgs {
        Cli::try_parse_from(line(words))
            .expect("a valid line")
            .reader
    }

    fn export(flags: &[&str]) -> ExportArgs {
        let words = [&["export", "book.epub"], flags].concat();
        let cli = Cli::try_parse_from(line(&words)).expect("a valid line");
        let Some(Command::Export(export)) = cli.command else {
            panic!("export was not an export");
        };
        export
    }

    fn file() -> Settings {
        Settings {
            voice: VoiceKind::Kokoro,
            speaker: Some("5".to_owned()),
            models: Some(PathBuf::from("/m/kokoro")),
            translator: PathBuf::from("/m/translator"),
            dictionary: Some(PathBuf::from("/d/cedict.u8")),
            auto_queue: true,
            theme: ThemeName::Dark,
            ..Settings::default()
        }
    }

    /// Nothing on the command line is the file; the file's defaults are
    /// the built-in ones.
    #[test]
    fn the_file_stands_where_no_flag_is_given() {
        let (settings, batch) = reader(&[]).over(file());
        assert_eq!(settings, file());
        assert_eq!(batch, None);

        let (bare, _) = reader(&[]).over(Settings::default());
        assert_eq!(bare, Settings::default());
    }

    #[test]
    fn a_flag_given_stands_over_the_file() {
        let (settings, _) = reader(&[
            "--speaker",
            "7",
            "--translator",
            "/t",
            "--dictionary",
            "/d2",
            "--cpu",
            "--no-auto-queue",
            "--touch",
        ])
        .over(file());
        assert_eq!(settings.speaker.as_deref(), Some("7"));
        assert_eq!(settings.translator, PathBuf::from("/t"));
        assert_eq!(settings.dictionary, Some(PathBuf::from("/d2")));
        assert!(settings.cpu);
        assert!(!settings.auto_queue);
        assert!(settings.touch);
        assert_eq!(settings.voice, VoiceKind::Kokoro);
        assert_eq!(settings.models, Some(PathBuf::from("/m/kokoro")));
    }

    /// A file's `cpu = true` is turned off for the reader and an export
    /// alike, and of both flags the last stands.
    #[test]
    fn a_files_cpu_is_turned_off_by_a_flag() {
        let on_cpu = || Settings {
            cpu: true,
            ..file()
        };
        for (words, from_off, from_on) in [
            (&[][..], false, true),
            (&["--no-cpu"], false, false),
            (&["--cpu", "--no-cpu"], false, false),
            (&["--no-cpu", "--cpu"], true, true),
        ] {
            assert_eq!(reader(words).over(file()).0.cpu, from_off, "{words:?}");
            assert_eq!(reader(words).over(on_cpu()).0.cpu, from_on, "{words:?}");
        }

        assert!(!export(&["--no-cpu"]).over(on_cpu()).voice.cpu);
    }

    /// The file's speaker and directory were its voice's, and are not
    /// carried over to another the command line names.
    #[test]
    fn another_voice_named_leaves_the_files_speaker_behind() {
        let (other, _) = reader(&["--voice", "qwen3"]).over(file());
        assert_eq!(other.voice, VoiceKind::Qwen3);
        assert_eq!((other.speaker, other.models), (None, None));

        let (same, _) = reader(&["--voice", "kokoro"]).over(file());
        assert_eq!(same.speaker.as_deref(), Some("5"));
    }

    #[test]
    fn an_export_takes_the_same_flags_over_the_file() {
        let settings = export(&["--voice", "qwen3"]).over(file());
        assert_eq!(settings.voice.voice, VoiceKind::Qwen3);
        assert_eq!(settings.voice.speaker, None);
        assert_eq!(settings.dictionary, Some(PathBuf::from("/d/cedict.u8")));
    }

    /// `--lang` is taken off the line wherever it is, and not past the end
    /// of the flags; one that names no language stays for the parser.
    #[test]
    fn the_language_is_taken_off_the_line() {
        for (words, language, left) in [
            (&["--lang", "en"][..], Some(Language::En), &[][..]),
            (
                &["export", "b.epub", "--lang=zh-Hant"],
                Some(Language::ZhHant),
                &["export", "b.epub"],
            ),
            (
                &["--lang", "auto", "fetch", "kokoro"],
                Some(Language::Auto),
                &["fetch", "kokoro"],
            ),
            (&["--lang", "fr"], None, &["--lang", "fr"]),
            (&["--lang"], None, &["--lang"]),
            (&["--", "--lang", "en"], None, &["--", "--lang", "en"]),
            (&["book.epub"], None, &["book.epub"]),
        ] {
            let mut taken_from = line(words);
            assert_eq!(take_lang(&mut taken_from), language, "{words:?}");
            assert_eq!(taken_from, line(left), "{words:?}");
        }
    }

    /// The language may come before a subcommand or after it, and the
    /// subcommand is still the one named rather than a book.
    #[test]
    fn a_language_before_a_subcommand_leaves_it_one() {
        for words in [
            &["--lang", "en", "export", "b.epub"][..],
            &["export", "b.epub", "--lang", "en"],
            &["--lang", "zh-Hant", "--lang", "en", "export", "b.epub"],
        ] {
            let mut line = line(words);
            let taken = std::iter::from_fn(|| take_lang(&mut line)).last();
            assert_eq!(taken, Some(Language::En), "{words:?}");
            let cli = Cli::try_parse_from(line).expect("a valid line");
            let Some(Command::Export(export)) = cli.command else {
                panic!("{words:?} was not an export");
            };
            assert_eq!(export.book, PathBuf::from("b.epub"));
        }
        for words in [&["--lang", "fr"][..], &["--lang", "fr", "export", "b.epub"]] {
            let mut line = line(words);
            assert_eq!(take_lang(&mut line), None, "{words:?}");
            assert!(Cli::try_parse_from(line).is_err(), "{words:?}");
        }
    }

    /// The help is said in the language asked for, which is settled before
    /// the parser builds it. Both locales in one test, in a process of its
    /// own: the locale is one for the whole process.
    #[test]
    fn the_help_is_said_in_the_language_asked_for() {
        crate::test_process::in_own_process(
            "cli::merge::tests::the_help_is_said_in_the_language_asked_for",
            || {
                let help = |words: &[&str]| {
                    let mut line = line(words);
                    let language = take_lang(&mut line).expect("a language");
                    crate::common::i18n::set(language.locale(crate::common::i18n::Locale::En));
                    let refused = Cli::try_parse_from(line).expect_err("help is an early exit");
                    assert_eq!(refused.kind(), clap::error::ErrorKind::DisplayHelp);
                    refused.render().to_string()
                };
                let english = help(&["--lang", "en", "--help"]);
                assert!(english.contains("A focused reader"), "{english}");
                let chinese = help(&["fetch", "--help", "--lang=zh-Hant"]);
                assert!(chinese.contains("下載"), "{chinese}");
            },
        );
    }
}

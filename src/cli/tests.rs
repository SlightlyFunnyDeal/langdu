use super::*;

fn parsed(line: &[&str]) -> Cli {
    Cli::try_parse_from(["langdu"].iter().chain(line)).expect("a valid line")
}

/// Today's line still opens the reader, and the subcommand spells the
/// same thing.
#[test]
fn a_bare_book_and_tui_open_the_same_reader() {
    let bare = parsed(&["book.epub", "--voice", "kokoro"]);
    assert!(bare.command.is_none());
    assert_eq!(bare.reader.book, Some(PathBuf::from("book.epub")));
    assert_eq!(bare.reader.voice.voice, Some(Voice::Kokoro));

    let Some(Command::Tui(named)) = parsed(&["tui", "book.epub"]).command else {
        panic!("tui was not the reader");
    };
    assert_eq!(named.book, Some(PathBuf::from("book.epub")));
}

/// A path given on the command line is read from where it is run, not
/// from the data directory a relative path in the settings is in.
#[test]
fn a_path_flag_is_read_from_where_it_is_run() {
    let here = std::env::current_dir().expect("a working directory");
    let line = parsed(&[
        "--models",
        "m",
        "--translator",
        "/t",
        "--dictionary",
        "d.u8",
    ]);
    assert_eq!(line.reader.voice.models, Some(here.join("m")));
    assert_eq!(line.reader.voice.translator, Some(PathBuf::from("/t")));
    assert_eq!(line.reader.dictionary, Some(here.join("d.u8")));
}

/// The window takes the terminal's line: a book and the same flags.
#[test]
fn desktop_opens_a_window_on_the_terminal_s_line() {
    let Some(Command::Desktop(named)) =
        parsed(&["desktop", "book.epub", "--voice", "kokoro"]).command
    else {
        panic!("desktop was not the window");
    };
    assert_eq!(named.book, Some(PathBuf::from("book.epub")));
    assert_eq!(named.voice.voice, Some(Voice::Kokoro));
}

/// The parser's spelling of a voice is the one the fetch and the
/// client's own messages use for it.
#[test]
fn a_voice_is_spelled_as_the_client_names_it() {
    for voice in Voice::value_variants() {
        let named = voice.to_possible_value().expect("a spelling");
        assert_eq!(named.get_name(), VoiceKind::from(*voice).name());
    }
}

/// An export reads its clips back from the cache, so it has no way to
/// be asked to keep none.
#[test]
fn an_export_takes_no_cache_flag() {
    assert!(Cli::try_parse_from(["langdu", "export", "book.epub", "--no-cache"]).is_err());
    let Some(Command::Export(export)) =
        parsed(&["export", "book.epub", "out.epub", "--translate"]).command
    else {
        panic!("export was not an export");
    };
    assert_eq!(export.to, Some(PathBuf::from("out.epub")));
    assert!(export.translate);
}

/// The fetch takes each piece by its name, as many as are asked for.
#[test]
fn a_fetch_takes_every_piece_by_name() {
    let Some(Command::Fetch(fetch)) = parsed(&[
        "fetch",
        "models",
        "translator",
        "1.7b",
        "kokoro",
        "primetts",
        "recordings",
        "moe-concised",
        "moe-revised",
        "moe-idioms",
        "moe-taigi",
        "moe-hakka-sixian",
        "moe-hakka-hailu",
        "moe-hakka-dapu",
        "moe-hakka-raoping",
        "moe-hakka-zhaoan",
        "moe-hakka-nansixian",
        "soothill",
        "dingfubao",
        "nanshan",
        "dharmaraksa",
        "kangxi",
        "nti-terms",
        "nti-names",
        "huilin",
        "fgs-glossary",
        "cnotes-classical",
        "yupian",
        "guangyun",
    ])
    .command
    else {
        panic!("fetch was not a fetch");
    };
    assert_eq!(fetch.what.len(), 28);
    assert!(Cli::try_parse_from(["langdu", "fetch", "whisper"]).is_err());
    assert!(Cli::try_parse_from(["langdu", "fetch", "cedict"]).is_err());
}

/// A first reading needs the voice it starts with and the card's
/// recordings: the dictionary is built in. A bare `fetch` asks for those.
#[test]
fn a_bare_fetch_gets_what_a_first_reading_needs() {
    let voice = crate::client::settings::Settings::default()
        .voice
        .fetchable();

    assert_eq!(FIRST_RUN, [voice, Fetchable::Recordings]);
}

/// A dictionary is imported from one or more of its files, and a name
/// may stand in for the one they give.
#[test]
fn a_dictionary_import_takes_its_files_and_a_name() {
    let Some(Command::Dict(dict)) = parsed(&[
        "dict",
        "import",
        "moe.mdx",
        "a.ifo",
        "a.idx",
        "--name",
        "教育部",
    ])
    .command
    else {
        panic!("dict was not a dictionary command");
    };
    let DictAction::Import { files, name } = dict.action;
    assert_eq!(files.len(), 3);
    assert_eq!(name.as_deref(), Some("教育部"));
    assert!(Cli::try_parse_from(["langdu", "dict", "import"]).is_err());
}

#[test]
fn a_batch_below_one_is_refused() {
    assert!(Cli::try_parse_from(["langdu", "--batch", "0"]).is_err());
}

/// What the reader is told to run names something the command line
/// takes, what it takes back is what was named, and each says what it is.
///
/// The language is one for the whole process, and is the one every test
/// beside this sets, so that none changes it between the two readings.
#[test]
fn every_fetchable_is_named_as_the_command_line_takes_it() {
    crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
    for what in Fetchable::ALL {
        let name = what.name();
        let taken = <Fetchable as ValueEnum>::from_str(name, false);
        assert_eq!(taken.ok(), Some(what), "{name}");
        let value = what.to_possible_value().expect("every piece is offered");
        let help = value.get_help().map(ToString::to_string);
        assert_eq!(help, Some(what.about()), "{name}");
    }
}

/// A build with the window's fonts in it, as a clone's is, offers no download
/// of them in the help or the completions, and still takes the name.
#[test]
fn fonts_built_in_are_not_offered() {
    let mut command = said::said(Cli::command());
    let fetch = command.find_subcommand_mut("fetch").expect("it is one");
    let help = fetch.render_long_help().to_string();
    let mut script = Vec::new();
    assert_eq!(complete(Shell::Bash, &mut script), ExitCode::SUCCESS);
    let script = String::from_utf8(script).expect("text");

    for offered in [help, script] {
        assert!(offered.contains("recordings"), "{offered}");
        assert!(
            !offered.contains("- fonts") && !offered.contains(" fonts "),
            "{offered}"
        );
    }
    assert!(Cli::try_parse_from(["langdu", "fetch", "fonts"]).is_ok());
}

/// Every name has a way of its own to be fetched: under a root that cannot
/// hold a directory, each fails at once, before reaching the network, rather
/// than panicking for want of an arm.
#[test]
fn every_name_has_a_way_to_be_fetched() {
    let root = crate::client::fixtures::temp_dir("fetch-nowhere");
    std::fs::write(&root, b"").expect("a file where the root would be");
    for what in Fetchable::ALL {
        let stop = std::sync::atomic::AtomicBool::default();
        let fetched = crate::client::fetch::fetch(what, &root, &stop, &mut |_| {});
        assert!(fetched.is_err(), "{what:?}");
    }
    let _ = std::fs::remove_file(root);
}

/// What a package installs as the shell's completions names the commands.
#[test]
fn completions_name_the_commands() {
    let mut out = Vec::new();
    assert_eq!(complete(Shell::Bash, &mut out), ExitCode::SUCCESS);

    let script = String::from_utf8(out).expect("text");
    assert!(script.contains("fetch"), "{script}");
}

/// The man page is roff, and it names the commands.
#[test]
fn the_man_page_names_the_commands() {
    let mut out = Vec::new();
    assert_eq!(manual(&mut out), ExitCode::SUCCESS);

    let page = String::from_utf8(out).expect("text");
    assert!(page.contains(".TH langdu"), "{page}");
    assert!(page.contains("fetch"), "{page}");
}

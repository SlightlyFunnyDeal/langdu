//! What keeps the catalogue whole, since nothing at compile time does: a
//! key a locale lacks, a placeholder a translation dropped, a key the code
//! asks for that no file has, and text left in the code instead of the
//! catalogue all compile, and would show the reader a key or a hole.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::common::command::commands;
use crate::common::keys::{Holder, bindings};

/// The locales the catalogue has; English is the base the others answer to.
const BASE: &str = "en";
pub(crate) const LOCALES: [&str; 2] = ["en", "zh-Hant"];

/// The sites allowed to build a key at runtime: a command's doc and its
/// hint, named by the command, which `every_command_has_its_doc` and
/// `every_bound_command_has_its_hint` cover instead, the help's name for a
/// holder's area, which `every_holder_names_its_area` covers, and what a piece
/// to download is, which `every_piece_has_a_name_of_its_own` covers.
const DYNAMIC_KEYS: [&str; 4] = [
    "src/common/command/mod.rs",
    "src/ui/chrome/help/rows.rs",
    "src/client/fetch/mod.rs",
    "src/ui/page_words.rs",
];

/// Where Chinese is content rather than something the app says, and so
/// stays in the code: input spellings, what a book or a voice is given,
/// what a page is parsed with, and test data.
const CONTENT: [&str; 14] = [
    // A command's Chinese spellings, which are typed rather than shown.
    "src/common/command/table/",
    // What a saved book is titled and its chapters named, in its language.
    "src/epub/",
    // What a voice is told to say for a symbol.
    "src/tts/text/",
    // What a voice reads a character as, where its lexicon does not say.
    "src/tts/primetts/text/",
    // The characters whose tone changes, and the numerals beside them.
    "src/reader/sandhi.rs",
    // What stands on a page for a picture and a scene break.
    "src/ui/reading/layout/units.rs",
    // What stands in a dictionary's entry for a picture.
    "src/dictionary/html.rs",
    // What a page's title sets the site's name apart from the headline with.
    "src/client/article/mod.rs",
    // What a site's own lines and links are known by.
    "src/client/article/wording.rs",
    // The news sources followed by default, by the names they call themselves.
    "src/client/news/defaults.rs",
    // What a voice is told to say as a speaker's sample.
    "src/client/voice/asking.rs",
    // The columns and markers the ministry's dictionaries are read by.
    "src/dictionary/moe/",
    // The header and markers 廣韻 is read by.
    "src/dictionary/delimited.rs",
    // What langdu lists the dictionaries it fetches as.
    "src/client/fetch/names.rs",
];

/// What shows a reader the text it is handed: a toast, a refusal, a widget
/// or the shell.
const SINKS: [&str; 14] = [
    "Outcome::refused(",
    ".say(",
    ".say_for(",
    ".warn(",
    ".tell(",
    ".stay(",
    "Line::raw(",
    "Line::styled(",
    "Span::raw(",
    "Span::styled(",
    "Paragraph::new(",
    "pane(",
    "list_item(",
    // And `eprintln!`, which ends the same.
    "println!(",
];

/// The window's launcher, which links nothing of the library and so has no
/// catalogue to speak from.
const LAUNCHER: &str = "src/bin/desktop.rs";

/// Files that are tests or test support wholly.
const TEST_FILES: [&str; 6] = [
    "tests.rs",
    "fixtures.rs",
    "test_harness.rs",
    "double.rs",
    "device_tests.rs",
    "round_trip.rs",
];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn files_under(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_under(&path, extension));
        } else if path.extension().is_some_and(|ext| ext == extension) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Every key of `locale` and its text, from every file named for it.
///
/// The files are kept flat - `key: "text"` a line - so this reads them
/// without a YAML parser, and refuses anything else rather than guessing.
pub(crate) fn catalogue(locale: &str) -> BTreeMap<String, String> {
    let mut keys = BTreeMap::new();
    let root = repository().join("assets/locales");
    for file in files_under(&root, "yml") {
        if file.file_stem().and_then(|stem| stem.to_str()) != Some(locale) {
            continue;
        }
        let text = fs::read_to_string(&file).expect("a catalogue file");
        for (at, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') || line == "_version: 1" {
                continue;
            }
            let (key, value) = line
                .split_once(": \"")
                .filter(|(_, value)| value.ends_with('"'))
                .unwrap_or_else(|| panic!("{}:{}: not `key: \"text\"`", file.display(), at + 1));
            let value = value[..value.len() - 1].replace("\\\"", "\"");
            let earlier = keys.insert(key.to_owned(), value);
            assert!(earlier.is_none(), "{key} is in {locale} twice");
        }
    }
    keys
}

fn placeholders(text: &str) -> BTreeSet<&str> {
    text.match_indices("%{")
        .filter_map(|(at, _)| {
            let rest = &text[at + 2..];
            rest.find('}').map(|end| &rest[..end])
        })
        .collect()
}

#[test]
fn every_locale_has_every_key_of_the_base() {
    let base = catalogue(BASE);
    assert!(!base.is_empty(), "the base catalogue is empty");
    for locale in LOCALES {
        let keys: BTreeSet<_> = catalogue(locale).into_keys().collect();
        let expected: BTreeSet<_> = base.keys().cloned().collect();
        let missing: Vec<_> = expected.difference(&keys).collect();
        let extra: Vec<_> = keys.difference(&expected).collect();
        assert!(missing.is_empty(), "{locale} lacks {missing:?}");
        assert!(extra.is_empty(), "{locale} has keys en does not: {extra:?}");
    }
}

#[test]
fn every_translation_keeps_the_placeholders_of_the_base() {
    let base = catalogue(BASE);
    for locale in LOCALES {
        for (key, text) in catalogue(locale) {
            let expected = placeholders(&base[&key]);
            assert_eq!(placeholders(&text), expected, "{locale} {key}");
        }
    }
}

#[test]
fn every_key_the_code_asks_for_is_in_the_base() {
    let base = catalogue(BASE);
    let root = repository();
    let mut unknown = Vec::new();
    let mut dynamic = Vec::new();
    for file in files_under(&root.join("src"), "rs") {
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .display()
            .to_string();
        // This file names the macro it looks for.
        if relative == file!() {
            continue;
        }
        let text = fs::read_to_string(&file).expect("a source file");
        for (at, _) in text.match_indices("t!(") {
            // The macro, not a word ending in t.
            if text[..at]
                .chars()
                .last()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }
            let after = text[at + 3..].trim_start();
            match after
                .strip_prefix('"')
                .and_then(|rest| rest.split_once('"'))
            {
                Some((key, _)) if base.contains_key(key) => {}
                Some((key, _)) => unknown.push(format!("{relative}: {key}")),
                None if DYNAMIC_KEYS.contains(&relative.as_str()) => {}
                None => dynamic.push(relative.clone()),
            }
        }
    }
    assert!(unknown.is_empty(), "keys no file has: {unknown:#?}");
    assert!(dynamic.is_empty(), "keys built at runtime in: {dynamic:#?}");
}

#[test]
fn every_command_has_its_doc() {
    let base = catalogue(BASE);
    for command in commands() {
        let key = format!("command.{}.doc", command.name);
        assert!(base.contains_key(&key), "{key} is missing");
    }
}

#[test]
fn every_bound_command_has_its_hint() {
    let base = catalogue(BASE);
    for binding in bindings() {
        let (command, _) = binding.command().expect("a binding names a command");
        let key = format!("command.{}.hint", command.name);
        assert!(base.contains_key(&key), "{key} is missing");
    }
}

#[test]
fn every_holder_names_its_area() {
    let base = catalogue(BASE);
    for holder in Holder::ALL {
        let key = format!("help.area.{}", holder.name().to_ascii_lowercase());
        assert!(base.contains_key(&key), "{key} is missing");
    }
}

/// Whether `c` is a CJK character or CJK punctuation.
const fn is_han(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{303f}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
}

/// The source of a file up to its first inline test module, which is
/// where its own tests and their fixtures start: `mod`, or `pub mod` or
/// `pub(...) mod` where the code beside it reaches in.
fn shipped(text: &str) -> &str {
    text.match_indices("#[cfg(test)]\n")
        .find(|(at, _)| {
            (text[*at..].lines().nth(1))
                .and_then(|line| line.strip_suffix(" {")?.split_once("mod "))
                .is_some_and(|(seen, _)| {
                    matches!(seen, "" | "pub ") || seen.starts_with("pub(") && seen.ends_with(") ")
                })
        })
        .map_or(text, |(at, _)| &text[..at])
}

/// Every source file under `dir`, a path from the repository, that ships:
/// its path from the repository and its code up to its tests. Test files,
/// `tests/` folders and benchmarks are left out.
pub(crate) fn shipped_sources(dir: &str) -> Vec<(String, String)> {
    let root = repository();
    let mut found = Vec::new();
    for file in files_under(&root.join(dir), "rs") {
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .display()
            .to_string();
        let name = file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if TEST_FILES.contains(&name)
            || relative.contains("/tests/")
            // A benchmark is test code wholly, its sentences what it times.
            || relative.contains("/bench/")
        {
            continue;
        }
        let text = fs::read_to_string(&file).expect("a source file");
        found.push((relative, shipped(&text).to_owned()));
    }
    found
}

/// The string literals on a line of code, its comment left out.
pub(crate) fn literals(line: &str) -> impl Iterator<Item = &str> {
    let code = line.split("//").next().unwrap_or_default();
    code.split('"').skip(1).step_by(2)
}

/// A test module the code beside it reaches into is declared with a
/// visibility, and its fixtures are still not shipped; a test module in a
/// file of its own is left to the paths.
#[test]
fn a_test_module_with_a_visibility_is_not_shipped() {
    let code = "fn shipped() {}\n";
    for opened in ["mod", "pub mod", "pub(super) mod", "pub(crate) mod"] {
        let text =
            format!("{code}\n#[cfg(test)]\n{opened} tests {{\n    const 字: &str = \"字\";\n}}\n");
        assert_eq!(shipped(&text), format!("{code}\n"), "{opened}");
    }
    let apart = format!("{code}\n#[cfg(test)]\npub(crate) mod tests;\n");
    assert_eq!(shipped(&apart), apart);
}

#[test]
fn no_text_is_left_in_the_code() {
    let mut left = Vec::new();
    for (relative, text) in shipped_sources("src") {
        if CONTENT.iter().any(|allowed| relative.starts_with(allowed)) {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if literals(line).any(|literal| literal.chars().any(is_han)) {
                left.push(format!("{relative}:{}", at + 1));
            }
        }
    }
    assert!(left.is_empty(), "text left in the code: {left:#?}");
}

/// The phrases `code` hands straight to a sink: literals of more than one
/// word, whether written as they are or through `format!`. One put in a
/// variable first is not seen.
fn phrases_shown(code: &str) -> Vec<String> {
    let code = code.replace("format!(", "");
    let is_phrase = |literal: &str| {
        (literal.as_bytes().windows(3))
            .any(|at| at[0].is_ascii_alphabetic() && at[1] == b' ' && at[2].is_ascii_alphabetic())
    };
    SINKS
        .iter()
        .flat_map(|sink| code.match_indices(sink).map(|(at, _)| at + sink.len()))
        .filter_map(|at| {
            // Another call before the literal is what the literal is for,
            // `t!` above all.
            let (before, rest) = code[at..].split_once('"')?;
            let literal = rest.split('"').next()?;
            (!before.contains(['(', ')', ';']) && is_phrase(literal)).then(|| literal.to_owned())
        })
        .collect()
}

#[test]
fn a_phrase_handed_to_a_sink_is_found() {
    for code in [
        r#"toasts.warn("The disk is full");"#,
        r#"toasts.stay(Kind::Error, "The disk is full");"#,
        "println!(\n    \"The disk is full\"\n);",
        r#"Outcome::refused(format!("The disk {name} is full"))"#,
    ] {
        assert_eq!(phrases_shown(code).len(), 1, "{code}");
    }
    for code in [
        r#"toasts.warn(t!("disk.full", said = "not a phrase shown"));"#,
        r#"println!("{}", said);"#,
        r#"tracing::warn!("the disk is full");"#,
        r#"toasts.say(said); let key = "focus-move up";"#,
    ] {
        assert!(phrases_shown(code).is_empty(), "{code}");
    }
}

#[test]
fn no_english_is_written_straight_to_the_screen() {
    let mut left = Vec::new();
    for (relative, code) in shipped_sources("src") {
        if relative == LAUNCHER {
            continue;
        }
        left.extend(
            phrases_shown(&code)
                .into_iter()
                .map(|said| format!("{relative}: {said}")),
        );
    }
    assert!(left.is_empty(), "text left in the code: {left:#?}");
}

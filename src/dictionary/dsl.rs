//! ABBYY Lingvo's DSL, as `GoldenDict` reads it: headword lines, each card's
//! body indented beneath them, in bracket tags.
//!
//! Body lines start with a tab or a space:
//!
//! ```text
//! #NAME "ABC"
//! 好
//!     [m0][t]hǎo[/t][/m]
//!     [m1][p]adj.[/p] good[/m]
//!     [m2][*][ex]好吃 good to eat[/ex][/*][/m]
//! ```

use crate::dictionary::entry::{Body, RunKind};
use crate::dictionary::error::Error;
use crate::dictionary::import::{Imported, Named, decoded, stem, unpacked};
use crate::dictionary::index::Builder;

/// Imports a DSL file, gzipped or not.
pub(crate) fn import(file: Named<'_>) -> Result<Imported, Error> {
    let text = decoded(file.name, &unpacked(file)?)?;
    let name = header(&text, "#NAME").unwrap_or_else(|| stem(file.name).to_owned());
    let mut dictionary = Builder::new(&name);
    let mut headwords: Vec<String> = Vec::new();
    let mut body: Vec<&str> = Vec::new();
    for line in text.lines() {
        let is_body = line.starts_with([' ', '\t']);
        if is_body {
            body.push(line);
            continue;
        }
        if !body.is_empty() {
            card(&mut dictionary, &headwords, &body)?;
            headwords.clear();
            body.clear();
        }
        if !line.trim().is_empty() && !line.starts_with('#') {
            headwords.push(headword(line));
        }
    }
    if !headwords.is_empty() {
        card(&mut dictionary, &headwords, &body)?;
    }
    dictionary.finish()
}

/// A header's quoted value: `#NAME "ABC"` is `ABC`.
fn header(text: &str, key: &str) -> Option<String> {
    text.lines()
        .take_while(|line| line.starts_with('#') || line.trim().is_empty())
        .find_map(|line| line.strip_prefix(key))
        .map(|value| value.trim().trim_matches('"').to_owned())
        .filter(|value| !value.is_empty())
}

/// A headword as it reads: its `{unsorted}` parts dropped and its escapes
/// undone.
fn headword(line: &str) -> String {
    let mut word = String::new();
    let mut depth = 0_usize;
    let mut characters = line.trim().chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                if let Some(escaped) = characters.next().filter(|_| depth == 0) {
                    word.push(escaped);
                }
            }
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => word.push(character),
            _ => {}
        }
    }
    word
}

/// One card: its headwords and its body lines.
fn card(dictionary: &mut Builder, headwords: &[String], lines: &[&str]) -> Result<(), Error> {
    let first = headwords.first().map_or("", String::as_str);
    let mut body = Body::new();
    let mut reading = None;
    for (at, line) in lines.iter().enumerate() {
        let parsed = parse_line(line.trim_start(), first);
        if at == 0 && parsed.is_transcription_only() {
            reading = Some(parsed.text());
            continue;
        }
        body.line(parsed.indent);
        for (kind, text) in &parsed.runs {
            body.push(*kind, text);
        }
    }
    dictionary.push(
        headwords.iter().map(String::as_str),
        reading.as_deref(),
        body,
    )
}

/// A body line, read.
struct Parsed {
    indent: u8,
    runs: Vec<(RunKind, String)>,
    /// Whether every character of it was inside `[t]`.
    is_all_transcription: bool,
}

impl Parsed {
    const fn is_transcription_only(&self) -> bool {
        self.is_all_transcription && !self.runs.is_empty()
    }

    fn text(&self) -> String {
        self.runs.iter().map(|(_, text)| text.as_str()).collect()
    }
}

/// What the open tags make of the text inside them.
#[derive(Default)]
struct Open {
    tags: Vec<String>,
}

impl Open {
    fn kind(&self) -> RunKind {
        let semantic = self.tags.iter().rev().find_map(|tag| match tag.as_str() {
            "p" => Some(RunKind::Label),
            "ex" => Some(RunKind::Example),
            "ref" | "url" => Some(RunKind::Reference),
            _ => None,
        });
        semantic.unwrap_or_else(|| {
            let is_styled = self
                .tags
                .iter()
                .any(|tag| matches!(tag.as_str(), "b" | "i" | "u" | "c"));
            if is_styled {
                RunKind::Emphasis
            } else {
                RunKind::Plain
            }
        })
    }

    fn is_inside(&self, name: &str) -> bool {
        self.tags.iter().any(|tag| tag == name)
    }

    fn close(&mut self, name: &str) {
        if let Some(at) = self.tags.iter().rposition(|tag| tag == name) {
            self.tags.truncate(at);
        }
    }
}

/// Reads one body line: its `[m]` indent, its text in runs, and `~` written
/// as the card's headword.
fn parse_line(line: &str, headword: &str) -> Parsed {
    let mut parsed = Parsed {
        indent: 0,
        runs: Vec::new(),
        is_all_transcription: true,
    };
    let mut open = Open::default();
    let mut text = String::new();
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                if let Some(escaped) = characters.next() {
                    text.push(escaped);
                }
            }
            '~' => text.push_str(headword),
            '{' | '}' => {}
            '<' if characters.peek() == Some(&'<') => {
                characters.next();
                flush(&mut parsed, &open, &mut text);
                open.tags.push("ref".to_owned());
            }
            '>' if characters.peek() == Some(&'>') => {
                characters.next();
                flush(&mut parsed, &open, &mut text);
                open.close("ref");
            }
            '[' => {
                flush(&mut parsed, &open, &mut text);
                let tag: String = characters.by_ref().take_while(|&c| c != ']').collect();
                apply(&tag, &mut open, &mut parsed);
            }
            _ => text.push(character),
        }
    }
    flush(&mut parsed, &open, &mut text);
    parsed
}

/// A tag's effect: an indent, a tag opened, or one closed.
fn apply(tag: &str, open: &mut Open, parsed: &mut Parsed) {
    let tag = tag.trim();
    if let Some(closing) = tag.strip_prefix('/') {
        open.close(closing.trim());
        return;
    }
    let name = tag.split_whitespace().next().unwrap_or_default();
    if let Some(level) = name
        .strip_prefix('m')
        .and_then(|digits| digits.parse::<u8>().ok())
    {
        parsed.indent = level;
        return;
    }
    if name != "m" && name != "*" {
        open.tags.push(name.to_owned());
    }
}

/// Moves `text` into the line's runs, in the kind the open tags give it,
/// unless it is a media file's name, which nothing can show.
fn flush(parsed: &mut Parsed, open: &Open, text: &mut String) {
    if text.is_empty() {
        return;
    }
    if !open.is_inside("s") {
        if !open.is_inside("t") && !text.trim().is_empty() {
            parsed.is_all_transcription = false;
        }
        parsed.runs.push((open.kind(), std::mem::take(text)));
    }
    text.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::entry::{EntryRef, Line};
    use crate::dictionary::index::Dictionary;

    const FIXTURE: &str = include_str!("../../tests/fixtures/small.dsl");

    fn imported(text: &str, name: &str) -> Imported {
        import(Named {
            name,
            bytes: text.as_bytes(),
        })
        .expect("the fixture imports")
    }

    fn dictionary() -> Dictionary {
        imported(FIXTURE, "small.dsl").dictionary
    }

    fn texts(entry: EntryRef<'_>) -> Vec<(u8, String)> {
        entry
            .lines()
            .map(|line| (line.indent, line.text()))
            .collect()
    }

    #[test]
    fn the_header_names_the_dictionary() {
        assert_eq!(dictionary().name(), "小詞典");
    }

    #[test]
    fn each_card_is_an_entry_with_its_reading_taken_from_its_first_line() {
        let dictionary = dictionary();
        let entries = dictionary.look_up("好");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].reading(), Some("hǎo"));
        assert_eq!(entries[1].reading(), Some("hào"));
    }

    #[test]
    fn indents_start_from_the_shallowest_line() {
        let dictionary = dictionary();
        let entry = dictionary.look_up("好")[0];
        assert_eq!(
            texts(entry),
            [
                (0, "adj. good".to_owned()),
                (1, "好吃 good to eat".to_owned()),
            ]
        );
    }

    #[test]
    fn tags_become_the_runs_they_mean() {
        let dictionary = dictionary();
        let lines: Vec<Line<'_>> = dictionary.look_up("好")[0].lines().collect();
        let kinds = |line: &Line<'_>| line.runs.iter().map(|run| run.kind).collect::<Vec<_>>();
        assert_eq!(kinds(&lines[0]), [RunKind::Label, RunKind::Plain]);
        assert_eq!(kinds(&lines[1]), [RunKind::Example]);

        let reference = dictionary.look_up("好好")[0];
        let line = reference.lines().next().expect("a line");
        assert_eq!(line.runs[1].kind, RunKind::Reference);
        assert_eq!(line.runs[1].text, "好");
    }

    #[test]
    fn consecutive_headword_lines_are_one_card() {
        let dictionary = dictionary();
        let traditional = dictionary.look_up("臺灣");
        assert_eq!(traditional.len(), 1);
        assert_eq!(
            traditional[0].headwords().collect::<Vec<_>>(),
            ["臺灣", "台灣"]
        );
    }

    #[test]
    fn escapes_braces_tildes_and_media_read_as_text_would() {
        let dictionary = dictionary();
        let entry = dictionary.look_up("括號")[0];
        assert_eq!(
            texts(entry),
            [(
                0,
                "[brackets] stay; 括號 is the headword; uninvited/unexpected guest".to_owned()
            )]
        );
        assert_eq!(dictionary.look_up("括號(舊)"), []);
    }

    #[test]
    fn a_card_with_no_body_is_skipped_and_counted() {
        let imported = imported(FIXTURE, "small.dsl");
        assert_eq!(imported.skipped, 1);
        assert_eq!(imported.dictionary.look_up("空"), []);
    }

    #[test]
    fn a_utf16_file_with_no_name_takes_the_file_name() {
        let text = "天氣\n\t[m1]weather[/m]\n";
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let imported = import(Named {
            name: "Weather.dsl",
            bytes: &utf16,
        })
        .expect("it imports");
        assert_eq!(imported.dictionary.name(), "Weather");
        assert_eq!(
            texts(imported.dictionary.look_up("天氣")[0]),
            [(0, "weather".to_owned())]
        );
    }
}

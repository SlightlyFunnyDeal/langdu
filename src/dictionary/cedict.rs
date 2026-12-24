//! CC-CEDICT's line format: `TRADITIONAL SIMPLIFIED [reading] /sense/sense/`.

use crate::dictionary::entry::{Body, RunKind};
use crate::dictionary::error::Error;
use crate::dictionary::import::Imported;
use crate::dictionary::index::{Builder, Dictionary};

/// What CC-CEDICT itself is called on a card.
pub const CEDICT: &str = "CC-CEDICT";

impl Dictionary {
    /// Parses a file in CC-CEDICT's line format, calling it `name`.
    ///
    /// Comments and lines this module cannot read are skipped rather than
    /// refused, since one ragged line in a community file should not cost a
    /// reader its dictionary. Each sense becomes a numbered line.
    ///
    /// # Errors
    ///
    /// [`Error::Encoding`] if the bytes are not UTF-8, and [`Error::Empty`]
    /// if no line in them parsed.
    pub fn from_cedict(bytes: &[u8], name: &str) -> Result<Self, Error> {
        cedict(bytes, name).map(|imported| imported.dictionary)
    }
}

/// The same, and how many of its lines that parsed were left out.
pub(crate) fn cedict(bytes: &[u8], name: &str) -> Result<Imported, Error> {
    let text = std::str::from_utf8(bytes).map_err(|error| Error::Encoding {
        file: name.to_owned(),
        at: error.valid_up_to(),
    })?;
    let mut builder = Builder::new(name);
    for line in text.lines() {
        if let Some((headwords, reading, body)) = parse_line(line) {
            builder.push(headwords, Some(reading), body)?;
        }
    }
    builder.finish()
}

/// Reads one line into its two headwords, its reading, and its senses.
fn parse_line(line: &str) -> Option<([&str; 2], &str, Body)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (traditional, rest) = line.split_once(' ')?;
    let (simplified, rest) = rest.split_once(' ')?;
    let (reading, rest) = rest.strip_prefix('[')?.split_once(']')?;
    let mut body = Body::new();
    let senses = rest
        .trim()
        .trim_matches('/')
        .split('/')
        .filter(|sense| !sense.is_empty());
    for (at, sense) in senses.enumerate() {
        body.line(0);
        body.push(RunKind::Plain, &format!("{}. {sense}", at + 1));
    }
    Some(([traditional, simplified], reading, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::entry::EntryRef;

    const SMALL: &[u8] = include_bytes!("../../tests/fixtures/cedict-small.u8");

    fn fixture() -> Dictionary {
        Dictionary::from_cedict(SMALL, CEDICT).expect("the fixture parses")
    }

    fn lines(entry: EntryRef<'_>) -> Vec<String> {
        entry.lines().map(|line| line.text()).collect()
    }

    #[test]
    fn comments_and_unreadable_lines_are_skipped() {
        let dictionary = fixture();
        assert_eq!(dictionary.entry_count(), 12);
        assert_eq!(dictionary.look_up("這一行沒有格式"), []);
    }

    #[test]
    fn a_headword_is_found_in_either_script() {
        let dictionary = fixture();
        let traditional = dictionary.look_up("朗讀");
        let simplified = dictionary.look_up("朗读");
        assert_eq!(traditional.len(), 1);
        assert_eq!(lines(traditional[0])[0], "1. to read aloud");
        assert_eq!(simplified[0].headwords().next(), Some("朗讀"));
    }

    #[test]
    fn both_readings_of_a_headword_survive_in_file_order() {
        let dictionary = fixture();
        let entries = dictionary.look_up("好");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].reading(), Some("hao3"));
        assert_eq!(entries[1].reading(), Some("hao4"));
        assert_eq!(lines(entries[1])[0], "1. to be fond of");
    }

    #[test]
    fn a_word_the_file_lacks_looks_up_to_nothing() {
        assert_eq!(fixture().look_up("蘿蔔"), []);
    }

    #[test]
    fn a_headword_the_scripts_agree_on_is_held_once() {
        let dictionary = fixture();
        let entries = dictionary.look_up("世界");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].headwords().collect::<Vec<_>>(), ["世界"]);
    }

    #[test]
    fn every_sense_is_a_numbered_line() {
        let dictionary = fixture();
        assert_eq!(lines(dictionary.look_up("天氣")[0]), ["1. weather"]);
        assert_eq!(lines(dictionary.look_up("你")[0]).len(), 1);
        assert_eq!(lines(dictionary.look_up("好")[0]).len(), 7);
    }

    #[test]
    fn bytes_that_are_not_utf8_are_refused_where_they_stop() {
        let error = Dictionary::from_cedict(b"\xff", CEDICT).expect_err("not UTF-8");
        assert!(matches!(error, Error::Encoding { at: 0, .. }), "{error}");
    }

    #[test]
    fn a_file_with_no_entry_is_refused() {
        let error = Dictionary::from_cedict(b"# only a comment\n", CEDICT).expect_err("empty");
        assert!(matches!(error, Error::Empty(_)), "{error}");
    }
}

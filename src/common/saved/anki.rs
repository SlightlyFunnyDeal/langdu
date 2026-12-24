//! The saved words as a text file Anki imports.
//!
//! The file names its own shape in header lines, which Anki reads from
//! 2.1.54 on: tab-separated HTML, a note type called `langdu` with one
//! field a column, and the tags in the last. The word is the first field,
//! which is what Anki tells a duplicate by, so importing the list again
//! updates the notes it made before.

use std::fmt::Write;

use crate::reader::{Found, render_pinyin};

use super::SavedWord;

/// The note type the file asks for, which a reader makes once in Anki with
/// the fields [`FIELD_NAMES`] names.
const NOTE_TYPE: &str = "langdu";

/// The note type's fields, in the order the columns come.
const FIELD_NAMES: [&str; 7] = [
    "Word",
    "Reading",
    "Definition",
    "Sentence",
    "English",
    "Audio",
    "Source",
];

/// What the tags column is called, and which column it is.
const TAGS_NAME: &str = "Tags";
const TAGS_COLUMN: usize = FIELD_NAMES.len() + 1;

/// The tag every note carries, beside its book's.
const TAG: &str = "langdu";

/// What stands for a space in a tag, since a space ends one.
const TAG_SPACE: &str = "_";

/// What breaks a line inside a field.
const LINE_BREAK: &str = "<br>";

/// One note: a saved word with everything a card shows of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Card {
    /// The word, which is what Anki tells one note from another by.
    pub word: String,
    /// How it is read.
    pub reading: String,
    /// What a dictionary says of it, a line each.
    pub definition: Vec<String>,
    /// The sentence it was saved from.
    pub sentence: String,
    /// That sentence in English; empty where it was never translated.
    pub english: String,
    /// The file holding the sentence's audio, as Anki's media folder would
    /// name it.
    pub audio: Option<String>,
    /// Where it was met: the book and the chapter.
    pub source: String,
    /// The book's title, which the note is tagged with.
    pub book: String,
}

impl Card {
    /// `word` as a note, read as `reading` says and meaning what `found`,
    /// the dictionary a card offers first for it, holds: a line each, each
    /// entry under how it is read where the word has more than one. The
    /// English and the audio are a caller's to add, being what a cache
    /// holds.
    #[must_use]
    pub fn of(word: &SavedWord, reading: String, found: Option<&Found<'_>>) -> Self {
        let entries = found.map_or(&[][..], |found| &found.entries);
        let is_read_several_ways = entries.len() > 1;
        let is_as_written = found.is_some_and(|found| found.is_as_written);
        let definition = entries
            .iter()
            .flat_map(|entry| {
                let heading = entry.reading().filter(|_| is_read_several_ways);
                heading
                    .map(|reading| {
                        if is_as_written {
                            reading.to_owned()
                        } else {
                            render_pinyin(reading)
                        }
                    })
                    .into_iter()
                    .chain(entry.lines().map(|line| line.text()))
            })
            .collect();
        Self {
            word: word.word.clone(),
            reading,
            definition,
            sentence: word.sentence.clone(),
            source: word.source(),
            book: word.book.clone(),
            ..Self::default()
        }
    }
}

/// The whole file: the headers, then a row a card.
#[must_use]
pub fn rendered(cards: &[Card]) -> String {
    let mut file = format!(
        "#separator:tab\n#html:true\n#notetype:{NOTE_TYPE}\n#columns:{}\t{TAGS_NAME}\n#tags column:{TAGS_COLUMN}\n",
        FIELD_NAMES.join("\t")
    );
    for card in cards {
        let definition: Vec<String> = card.definition.iter().map(|line| escaped(line)).collect();
        let audio = card
            .audio
            .as_ref()
            .map(|name| format!("[sound:{}]", escaped(name)))
            .unwrap_or_default();
        let _ = writeln!(
            file,
            "{}\t{}\t{}\t{}\t{}\t{audio}\t{}\t{}",
            escaped(&card.word),
            escaped(&card.reading),
            definition.join(LINE_BREAK),
            emphasised(&card.sentence, &card.word),
            escaped(&card.english),
            escaped(&card.source),
            tags(&card.book),
        );
    }
    file
}

/// `sentence` with the first `word` in it in bold.
fn emphasised(sentence: &str, word: &str) -> String {
    match sentence.split_once(word) {
        Some((before, after)) if !word.is_empty() => {
            format!(
                "{}<b>{}</b>{}",
                escaped(before),
                escaped(word),
                escaped(after)
            )
        }
        _ => escaped(sentence),
    }
}

/// The note's tags: ours, and the book's title as one word.
fn tags(book: &str) -> String {
    let title: Vec<&str> = book.split_whitespace().collect();
    if title.is_empty() {
        return TAG.to_owned();
    }
    format!("{TAG} {}", title.join(TAG_SPACE))
}

/// A field as HTML, on one line.
///
/// A quote is escaped with the rest because Anki reads a field that opens
/// with one as quoted to the next.
fn escaped(field: &str) -> String {
    let mut escaped = String::with_capacity(field.len());
    for character in field.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\t' | '\n' | '\r' => escaped.push(' '),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests;

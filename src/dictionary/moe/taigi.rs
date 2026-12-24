//! 《臺灣台語常用詞辭典》, which the ministry publishes as a workbook of
//! many sheets joined by id: a word's row, its senses, their examples, its
//! other readings and characters, and the words near and opposite.
//!
//! A sheet is known by its name and its columns by theirs. Every sheet is
//! held until the last is read, then each word becomes an entry, in the
//! order of its sheet: some 100,000 short rows.

use std::collections::HashMap;

use crate::dictionary::entry::{Body, RunKind};
use crate::dictionary::error::Error;
use crate::dictionary::import::Imported;
use crate::dictionary::index::Builder;
use crate::dictionary::moe::entry::labelled;
use crate::dictionary::moe::sheet::Row;

#[cfg(test)]
mod tests;

/// What the dictionary is called, and its site, which its credit names.
pub const NAME: &str = "臺灣台語常用詞辭典";
pub const SITE: &str = "https://sutian.moe.edu.tw/";

/// The sheet of words, which is the workbook's first, and its id column.
const WORDS: &str = "詞目";
const WORD_ID: &str = "詞目id";
const SENSE_ID: &str = "義項id";

/// What the ministry marks a character it writes a word with for want of
/// its own: shown in the entry, and no part of the word a text is read by.
const REPLACED: &str = "【替】";
/// The kind of word that needs no saying.
const MAIN: &str = "主詞目";
/// The sheets of a word's other readings, each drawn under its name.
const SPOKEN: [&str; 3] = ["又唸作", "合音唸作", "俗唸作"];
/// The sheet of a word's other characters, drawn under its name.
const VARIANTS: &str = "異用字";
/// What the name of a sheet of related words ends in, and is drawn under.
const RELATED: [&str; 2] = ["近義", "反義"];
/// What parts the words of one line.
const COMMA: &str = "、";

/// Whether a workbook whose first row is `header`, in `sheet`, is this
/// dictionary's.
pub fn is_header(sheet: &str, header: &Row<'_>) -> bool {
    sheet == WORDS && header.cells().any(|(_, name)| name.trim() == WORD_ID)
}

/// The workbook as it is read.
#[derive(Default)]
pub struct Taigi {
    /// The sheet in hand: its name, and what its rows are.
    name: String,
    sheet: Sheet,
    words: Vec<Word>,
    /// What the other sheets say of a word, by its id.
    of_word: HashMap<String, Notes>,
    /// What they say of a sense, by its id, which no two words share.
    of_sense: HashMap<String, Notes>,
}

/// A row of the sheet of words.
struct Word {
    id: String,
    kind: String,
    characters: String,
    reading: String,
}

/// What the sheets say of one word, or of one sense.
#[derive(Default)]
struct Notes {
    /// A word's senses: each one's id, part of speech and text.
    senses: Vec<[String; 3]>,
    /// A sense's examples: each in characters, romanized, and in Mandarin.
    examples: Vec<[String; 3]>,
    /// A word's other readings, each with the sheet it is from.
    spoken: Vec<(&'static str, String)>,
    variants: Vec<String>,
    /// The words near and opposite, each with which it is.
    related: Vec<(&'static str, String)>,
}

/// What a sheet's rows are, with the columns each is read from.
#[derive(Default)]
enum Sheet {
    /// Id, kind, characters, reading.
    Words([usize; 4]),
    /// Word, id, part of speech, text.
    Senses([usize; 4]),
    /// Sense, characters, romanized, Mandarin.
    Examples([usize; 4]),
    /// Word and reading.
    Spoken(&'static str, [usize; 2]),
    /// Word and character.
    Variants([usize; 2]),
    /// The sense or the word, and the word related to it.
    Related {
        label: &'static str,
        is_of_sense: bool,
        columns: [usize; 2],
    },
    /// A sheet no entry is drawn from.
    #[default]
    Unread,
}

impl Sheet {
    /// What the sheet called `name` is, by its `header`.
    fn of(name: &str, header: &Row<'_>, file: &str) -> Result<Self, Error> {
        let find = |wanted: &str| {
            let found = header.cells().find(|(_, held)| held.trim() == wanted);
            found.map(|(at, _)| at)
        };
        let column = |wanted: &str| {
            find(wanted).ok_or_else(|| {
                Error::Unsupported(format!(
                    "{file} has no {wanted} column in its {name} sheet, which its entries need"
                ))
            })
        };
        let spoken = SPOKEN.iter().find(|sheet| **sheet == name);
        let related = RELATED.iter().find(|label| name.ends_with(**label));
        let sense = find(SENSE_ID);
        Ok(match name {
            WORDS => {
                let (kind, characters) = (column("詞目類型")?, column("漢字")?);
                Self::Words([column(WORD_ID)?, kind, characters, column("羅馬字")?])
            }
            "義項" => {
                let (class, text) = (column("詞性")?, column("解說")?);
                Self::Senses([column(WORD_ID)?, column(SENSE_ID)?, class, text])
            }
            "例句" => {
                let (characters, romanized) = (column("漢字")?, column("羅馬字")?);
                Self::Examples([column(SENSE_ID)?, characters, romanized, column("華語")?])
            }
            VARIANTS => Self::Variants([column(WORD_ID)?, column(VARIANTS)?]),
            _ => match (spoken, related) {
                (Some(label), _) => Self::Spoken(label, [column(WORD_ID)?, column("羅馬字")?]),
                (None, Some(label)) => Self::Related {
                    label,
                    is_of_sense: sense.is_some(),
                    columns: [
                        match sense {
                            Some(at) => at,
                            None => column(WORD_ID)?,
                        },
                        column("對應詞目漢字")?,
                    ],
                },
                (None, None) => Self::Unread,
            },
        })
    }
}

impl Taigi {
    /// Takes a row of the sheet called `sheet`: its header, where the
    /// sheet is a new one, else what the header said its rows are.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] if a sheet this reads lacks a column.
    pub fn push(&mut self, file: &str, sheet: &str, row: &Row<'_>) -> Result<(), Error> {
        if self.name != sheet {
            sheet.clone_into(&mut self.name);
            self.sheet = Sheet::of(sheet, row, file)?;
            return Ok(());
        }
        let cell = |column: usize| row.get(column).trim().to_owned();
        match self.sheet {
            Sheet::Words([id, kind, characters, reading]) => self.words.push(Word {
                id: cell(id),
                kind: cell(kind),
                characters: cell(characters),
                reading: cell(reading),
            }),
            Sheet::Senses([word, id, class, text]) => {
                let sense = [cell(id), cell(class), cell(text)];
                self.of_word
                    .entry(cell(word))
                    .or_default()
                    .senses
                    .push(sense);
            }
            Sheet::Examples([sense, characters, romanized, mandarin]) => {
                let example = [cell(characters), cell(romanized), cell(mandarin)];
                let notes = self.of_sense.entry(cell(sense)).or_default();
                notes.examples.push(example);
            }
            Sheet::Spoken(label, [word, reading]) => {
                let notes = self.of_word.entry(cell(word)).or_default();
                notes.spoken.push((label, cell(reading)));
            }
            Sheet::Variants([word, variant]) => {
                let notes = self.of_word.entry(cell(word)).or_default();
                notes.variants.push(cell(variant));
            }
            Sheet::Related {
                label,
                is_of_sense,
                columns: [key, related],
            } => {
                let held = if is_of_sense {
                    &mut self.of_sense
                } else {
                    &mut self.of_word
                };
                let notes = held.entry(cell(key)).or_default();
                notes.related.push((label, cell(related)));
            }
            Sheet::Unread => {}
        }
        Ok(())
    }

    /// The dictionary, into `builder`: an entry a word, found by its
    /// characters without their `【替】` and by each of its other
    /// characters, with its reading as the ministry writes it.
    ///
    /// # Errors
    ///
    /// What `builder` refuses.
    pub fn finish(self, mut builder: Builder) -> Result<Imported, Error> {
        let nothing = Notes::default();
        for word in &self.words {
            let notes = self.of_word.get(&word.id).unwrap_or(&nothing);
            let body = self.drawn(word, notes);
            let characters = word.characters.replace(REPLACED, "");
            let headwords = [characters.as_str()].into_iter();
            let headwords = headwords.chain(notes.variants.iter().map(String::as_str));
            builder.push(headwords, Some(&word.reading), body)?;
        }
        builder.finish()
    }

    /// A word's text: its mark and kind, its other readings, each sense
    /// with its examples and related words under it, then the words
    /// related to the word itself and its other characters.
    fn drawn(&self, word: &Word, notes: &Notes) -> Body {
        let mut body = Body::new();
        if word.characters.contains(REPLACED) {
            body.line(0);
            body.push(RunKind::Label, REPLACED);
        }
        if word.kind != MAIN {
            body.line(0);
            body.push(RunKind::Label, &word.kind);
        }
        for (label, reading) in &notes.spoken {
            labelled(&mut body, label, reading);
        }
        let nothing = Notes::default();
        for [id, class, text] in &notes.senses {
            body.line(0);
            body.push(RunKind::Label, class);
            if !class.is_empty() {
                body.push(RunKind::Plain, " ");
            }
            body.push(RunKind::Plain, text);
            let under = self.of_sense.get(id).unwrap_or(&nothing);
            for [characters, romanized, mandarin] in &under.examples {
                body.line(1);
                body.push(RunKind::Example, characters);
                body.line(2);
                body.push(RunKind::Plain, romanized);
                body.line(2);
                body.push(RunKind::Plain, mandarin);
            }
            related(&mut body, 1, &under.related);
        }
        related(&mut body, 0, &notes.related);
        labelled(&mut body, VARIANTS, &notes.variants.join(COMMA));
        body
    }
}

/// A line at `indent` for the words near, and one for those opposite,
/// where `related` has any: its label, then each word once.
fn related(body: &mut Body, indent: u8, related: &[(&'static str, String)]) {
    for label in RELATED {
        let mut words: Vec<&str> = Vec::new();
        for (_, word) in related.iter().filter(|(held, _)| *held == label) {
            if !words.contains(&word.as_str()) {
                words.push(word);
            }
        }
        for (at, word) in words.iter().enumerate() {
            if at == 0 {
                body.line(indent);
                body.push(RunKind::Label, label);
                body.push(RunKind::Plain, " ");
            } else {
                body.push(RunKind::Plain, COMMA);
            }
            body.push(RunKind::Reference, word);
        }
    }
}

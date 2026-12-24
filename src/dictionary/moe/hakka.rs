//! One row of 《臺灣客語辭典》 as an entry: its reading as the ministry
//! writes it, then its text line by line.
//!
//! The ministry publishes a file a dialect, all with one header, so the
//! dialect is known only by the file's name.

use crate::dictionary::entry::{Body, RunKind};
use crate::dictionary::error::Error;
use crate::dictionary::moe::entry::{Entry, labelled, lines, plain, under};
use crate::dictionary::moe::sheet::Row;

#[cfg(test)]
mod tests;

/// What the dictionary is called, and its site, which its credit names.
pub const NAME: &str = "臺灣客語辭典";
pub const SITE: &str = "https://hakkadict.moe.edu.tw/";

/// The dialects, as the ministry names each one's file: 南四縣腔 before the
/// 四縣腔 its name ends in.
const DIALECTS: [&str; 6] = ["南四縣腔", "四縣腔", "海陸腔", "大埔腔", "饒平腔", "詔安腔"];

/// What the ministry parts a cell's pieces with: a reading from the others
/// after it, one sense from the next.
const PART: char = '\u{3000}';

/// What the dictionary in `file` is called: by its dialect, where the
/// file's name still says which.
pub fn name(file: &str) -> String {
    match DIALECTS.iter().find(|dialect| file.contains(**dialect)) {
        Some(dialect) => format!("{NAME}（{dialect}）"),
        None => NAME.to_owned(),
    }
}

/// The columns of 《臺灣客語辭典》.
pub struct Hakka {
    headword: usize,
    class: usize,
    reading: usize,
    places: usize,
    senses: usize,
    examples: usize,
    related: [(usize, &'static str); 2],
}

impl Hakka {
    /// The columns, each of which an entry needs.
    pub fn from_columns(column: &dyn Fn(&str) -> Result<usize, Error>) -> Result<Self, Error> {
        Ok(Self {
            headword: column("詞目")?,
            class: column("詞性")?,
            reading: column("音讀")?,
            places: column("方言點")?,
            senses: column("釋義")?,
            examples: column("例句")?,
            related: [(column("相似詞")?, "相似詞"), (column("相反詞")?, "相反詞")],
        })
    }

    /// `row` as an entry: its first reading as its reading, then the
    /// readings after it, other places' readings, its part of speech, its
    /// senses, and the words near and opposite. Each line of examples goes
    /// under its sense where there is a line a sense, and after the senses
    /// where there is not.
    pub fn entry(&self, row: &Row<'_>) -> Entry {
        let mut readings = parts(row.get(self.reading));
        let reading = readings.next().unwrap_or_default();
        let mut body = Body::new();
        for other in readings {
            plain(&mut body, other);
        }
        labelled(&mut body, "方言點", row.get(self.places));
        body.line(0);
        body.push(RunKind::Label, row.get(self.class).trim());
        let senses: Vec<&str> = parts(row.get(self.senses)).collect();
        let examples: Vec<&str> = lines(row.get(self.examples)).collect();
        let is_paired = senses.len() == examples.len();
        for (at, sense) in senses.iter().enumerate() {
            plain(&mut body, sense);
            if is_paired {
                body.line(1);
                body.push(RunKind::Example, examples[at]);
            }
        }
        for example in examples.iter().filter(|_| !is_paired) {
            body.line(0);
            body.push(RunKind::Example, example);
        }
        for (column, label) in self.related {
            under(&mut body, label, RunKind::Reference, row.get(column));
        }
        Entry::new(row.get(self.headword), reading, body, 0)
    }
}

/// The pieces of a cell the ministry parts with ideographic spaces, each
/// trimmed, the empty ones left out.
fn parts(text: &str) -> impl Iterator<Item = &str> {
    text.split(PART)
        .map(str::trim)
        .filter(|part| !part.is_empty())
}

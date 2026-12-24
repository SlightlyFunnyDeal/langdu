//! A workbook the ministry publishes as an ods: every sheet's rows,
//! streamed out of its `content.xml`.
//!
//! The Taiwanese dictionary's is 70 MB of XML, so it is read as it unzips
//! rather than whole. What is read is what the ministry's two generators
//! write and what a spreadsheet saving one again does: a cell's paragraphs,
//! its spaces and breaks, a number kept as a value alone, and a cell said
//! once for a run of columns.

use std::io::{BufReader, Cursor};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use zip::ZipArchive;

use crate::dictionary::error::Error;
use crate::dictionary::html::entity;
use crate::dictionary::import::Named;
use crate::dictionary::moe::sheet::{Row, unreadable};

#[cfg(test)]
pub(super) mod tests;

/// What an ods is named, and where it keeps its sheets.
const EXTENSION: &str = ".ods";
const CONTENT: &str = "content.xml";

/// The most columns one cell is read into, however many it says it
/// repeats over: a file may claim any number, and none of the ministry's
/// sheets is a hundred columns wide.
const MOST_REPEATS: usize = 1024;

/// Whether `name` is an ods's.
pub fn is_ods(name: &str) -> bool {
    name.to_lowercase().ends_with(EXTENSION)
}

/// The day `file`'s sheets were written, as eight digits, which is the
/// only release an ods of the ministry's states; none if it states none.
pub fn release(file: Named<'_>) -> Option<String> {
    let mut archive = ZipArchive::new(Cursor::new(file.bytes)).ok()?;
    let date = archive.by_name(CONTENT).ok()?.last_modified()?;
    Some(format!(
        "{:04}{:02}{:02}",
        date.year(),
        date.month(),
        date.day()
    ))
}

/// Calls `each` with every row of `file` that has a cell, in order, and
/// the name of the sheet it is in.
///
/// # Errors
///
/// The file is no zip, holds no `content.xml`, its XML does not parse, or
/// `each` refused a row.
pub fn rows(
    file: Named<'_>,
    mut each: impl FnMut(&str, &Row<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let unreadable = |why: &dyn std::fmt::Display| unreadable(file.name, why);
    let mut archive = ZipArchive::new(Cursor::new(file.bytes)).map_err(|why| unreadable(&why))?;
    let content = archive.by_name(CONTENT).map_err(|why| unreadable(&why))?;
    let mut xml = Reader::from_reader(BufReader::new(content));
    let mut buffer = Vec::new();
    let mut sheets = Sheets::default();
    loop {
        let event = xml.read_event_into(&mut buffer);
        let mut is_row_end = false;
        match event.map_err(|why| unreadable(&why))? {
            Event::Start(element) => sheets.open(&element),
            Event::Empty(element) => {
                sheets.open(&element);
                is_row_end = sheets.close(element.local_name().as_ref());
            }
            Event::End(element) => is_row_end = sheets.close(element.local_name().as_ref()),
            Event::Text(content) => sheets.write(&content.xml10_content()),
            Event::GeneralRef(reference) => {
                let resolved = entity(&reference.xml10_content());
                sheets.write(resolved.as_deref().unwrap_or_default());
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
        if is_row_end && !sheets.row.is_empty() {
            each(&sheets.name, &sheets.row)?;
        }
        buffer.clear();
    }
}

/// The sheets as they are read: the one in hand, its row, and its cell.
#[derive(Default)]
struct Sheets {
    name: String,
    row: Row<'static>,
    column: usize,
    cell: Cell,
}

/// A cell being read.
#[derive(Default)]
struct Cell {
    /// Its paragraphs, a line each.
    text: String,
    /// What it holds as a number or a date, which is all of a cell written
    /// with no paragraph.
    value: Option<String>,
    /// How many columns it stands for.
    repeats: usize,
    paragraphs: usize,
    is_open: bool,
}

impl Sheets {
    /// Takes an element's opening.
    // shortcut: a paragraph is taken for its cell's wherever it stands, so
    // a comment on a cell would be read into it; the ministry's have none.
    fn open(&mut self, element: &BytesStart<'_>) {
        match element.local_name().as_ref() {
            "table" => self.name = attribute(element, "name").unwrap_or_default(),
            "table-row" => {
                self.row.clear();
                self.column = 0;
            }
            "table-cell" | "covered-table-cell" => {
                let repeats = attribute(element, "number-columns-repeated");
                self.cell = Cell {
                    value: attribute(element, "value"),
                    repeats: repeats.and_then(|said| said.parse().ok()).unwrap_or(1),
                    ..Cell::default()
                };
            }
            "p" => {
                if self.cell.paragraphs > 0 {
                    self.cell.text.push('\n');
                }
                self.cell.paragraphs += 1;
                self.cell.is_open = true;
            }
            "s" => {
                let spaces = attribute(element, "c").and_then(|said| said.parse().ok());
                self.write(&" ".repeat(spaces.unwrap_or(1).min(MOST_REPEATS)));
            }
            "line-break" => self.write("\n"),
            "tab" => self.write("\t"),
            _ => {}
        }
    }

    /// Takes the end of the element called `name`, and answers whether a
    /// row ended with it.
    // shortcut: a row said once for several is read once; the ministry
    // repeats none, and a spreadsheet repeats only its empty ones.
    fn close(&mut self, name: &str) -> bool {
        match name {
            "p" => self.cell.is_open = false,
            "table-cell" | "covered-table-cell" => self.keep(),
            "table-row" => return true,
            _ => {}
        }
        false
    }

    /// Adds `text` to the paragraph in hand.
    fn write(&mut self, text: &str) {
        if self.cell.is_open {
            self.cell.text.push_str(text);
        }
    }

    /// Puts the cell in hand in its row, at each column it stands for.
    fn keep(&mut self) {
        let cell = std::mem::take(&mut self.cell);
        let text = match cell.paragraphs {
            0 => cell.value.unwrap_or_default(),
            _ => cell.text,
        };
        let repeats = cell.repeats.max(1);
        if !text.is_empty() {
            let texts = std::iter::repeat_n(text, repeats.min(MOST_REPEATS));
            for (at, text) in texts.enumerate() {
                self.row.push(self.column.saturating_add(at), text);
            }
        }
        self.column = self.column.saturating_add(repeats);
    }
}

/// The attribute of `element` called `name`, whatever its prefix.
fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|held| held.key.local_name().as_ref() == name)
        .map(|held| held.value.into_owned())
}

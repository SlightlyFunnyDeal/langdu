//! A workbook's first sheet, streamed out of its xlsx: the shared strings
//! once, then each row as the cells it has, by column.
//!
//! The 重編本's sheet is 74 MB of XML and its strings 52 MB more, so the
//! sheet is read as it unzips rather than whole.

use std::fmt::Display;
use std::io::{BufReader, Cursor, Read};

use quick_xml::Reader;
use quick_xml::events::{BytesRef, Event};
use zip::ZipArchive;

use crate::dictionary::error::Error;
use crate::dictionary::html::entity;
use crate::dictionary::import::Named;

/// Where an xlsx keeps the strings its cells share, and its first sheet.
const STRINGS: &str = "xl/sharedStrings.xml";
// shortcut: the first sheet by its conventional name rather than through the
// workbook's relationships, which is where every ministry file keeps it.
const SHEET: &str = "xl/worksheets/sheet1.xml";

/// One row: the cells it has, each by its column from 0.
pub struct Row<'s> {
    cells: Vec<(usize, Cell)>,
    strings: &'s [String],
}

enum Cell {
    Shared(usize),
    Own(String),
}

impl Default for Row<'static> {
    /// A row with no cell yet, for a reader whose cells each hold their
    /// own text.
    fn default() -> Self {
        Self {
            cells: Vec::new(),
            strings: &[],
        }
    }
}

impl Row<'_> {
    /// Adds a cell holding `text` at `column`.
    pub(super) fn push(&mut self, column: usize, text: String) {
        self.cells.push((column, Cell::Own(text)));
    }

    /// Empties it for the next row.
    pub(super) fn clear(&mut self) {
        self.cells.clear();
    }

    /// Whether it has no cell.
    pub(super) const fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The text in `column`, empty where the row has no such cell.
    pub fn get(&self, column: usize) -> &str {
        let found = self.cells.iter().find(|(at, _)| *at == column);
        found.map_or("", |(_, cell)| self.text(cell))
    }

    /// Every cell's column and text, in the row's order.
    pub fn cells(&self) -> impl Iterator<Item = (usize, &str)> {
        self.cells.iter().map(|(at, cell)| (*at, self.text(cell)))
    }

    fn text<'a>(&'a self, cell: &'a Cell) -> &'a str {
        match cell {
            Cell::Shared(index) => self.strings.get(*index).map_or("", String::as_str),
            Cell::Own(text) => text,
        }
    }
}

/// Calls `each` with every row of `file`'s first sheet, in order: an xlsx,
/// or a zip holding one, whose largest xlsx is taken, so a column-notes
/// sheet packed beside the data is passed over.
///
/// # Errors
///
/// The file is no zip, holds no xlsx or no first sheet, its XML does not
/// parse, or `each` refused a row.
pub fn rows(
    file: Named<'_>,
    mut each: impl FnMut(&Row<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut archive =
        ZipArchive::new(Cursor::new(file.bytes)).map_err(|why| unreadable(file.name, why))?;
    if archive.index_for_name(SHEET).is_none() {
        let inner = largest_workbook(&mut archive, file.name)?;
        let workbook = Named {
            name: file.name,
            bytes: &inner,
        };
        return rows(workbook, each);
    }
    let strings = match archive.by_name(STRINGS) {
        Ok(entry) => shared_strings(entry).map_err(|why| unreadable(file.name, why))?,
        Err(_) => Vec::new(),
    };
    let sheet = archive
        .by_name(SHEET)
        .map_err(|why| unreadable(file.name, why))?;
    stream(sheet, &strings, &mut each).map_err(|why| match why {
        Streamed::Xml(why) => unreadable(file.name, why),
        Streamed::Refused(error) => error,
    })
}

pub(super) fn unreadable(name: &str, why: impl Display) -> Error {
    Error::Unreadable(format!("{name}: {why}"))
}

/// The bytes of the largest `.xlsx` in a zip that is not one itself.
fn largest_workbook(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, Error> {
    let mut largest: Option<(usize, u64)> = None;
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index_raw(index) else {
            continue;
        };
        let is_workbook = entry
            .name()
            .is_ok_and(|name| name.to_lowercase().ends_with(".xlsx"));
        if is_workbook && largest.is_none_or(|(_, size)| entry.size() > size) {
            largest = Some((index, entry.size()));
        }
    }
    let Some((index, _)) = largest else {
        return Err(Error::Unsupported(format!("{name} holds no xlsx workbook")));
    };
    let mut entry = archive
        .by_index(index)
        .map_err(|why| unreadable(name, why))?;
    // The size a zip states for an entry is not trusted with an allocation.
    let mut bytes = Vec::new();
    entry
        .read_to_end(&mut bytes)
        .map_err(|why| unreadable(name, why))?;
    Ok(bytes)
}

/// Every shared string, in order, its phonetic guides left out.
fn shared_strings(entry: impl Read) -> Result<Vec<String>, quick_xml::Error> {
    let mut xml = Reader::from_reader(BufReader::new(entry));
    let mut buffer = Vec::new();
    let mut strings = Vec::new();
    let mut text = Text::default();
    loop {
        match xml.read_event_into(&mut buffer)? {
            Event::Start(element) => match element.local_name().as_ref() {
                "sst" => {
                    let count = element.try_get_attribute("uniqueCount").ok().flatten();
                    let count = count.and_then(|count| count.value.parse().ok());
                    strings.reserve(count.unwrap_or(0));
                }
                "si" => text.clear(),
                "t" => text.is_open = true,
                "rPh" => text.is_phonetic = true,
                _ => {}
            },
            Event::End(element) => match element.local_name().as_ref() {
                "si" => strings.push(text.take()),
                "t" => text.is_open = false,
                "rPh" => text.is_phonetic = false,
                _ => {}
            },
            Event::Empty(element) if element.local_name().as_ref() == "si" => {
                strings.push(String::new());
            }
            Event::Text(content) => text.push(&content.xml10_content()),
            Event::GeneralRef(reference) => text.push_reference(&reference),
            Event::Eof => return Ok(strings),
            _ => {}
        }
        buffer.clear();
    }
}

/// Why streaming a sheet stopped: its XML, or a row the caller refused.
enum Streamed {
    Xml(quick_xml::Error),
    Refused(Error),
}

/// Reads the sheet's rows as it unzips, calling `each` at every row's end.
fn stream(
    sheet: impl Read,
    strings: &[String],
    each: &mut impl FnMut(&Row<'_>) -> Result<(), Error>,
) -> Result<(), Streamed> {
    let mut xml = Reader::from_reader(BufReader::new(sheet));
    let mut buffer = Vec::new();
    let mut row = Row {
        cells: Vec::new(),
        strings,
    };
    let (mut column, mut is_shared) = (0, false);
    let mut text = Text::default();
    loop {
        match xml.read_event_into(&mut buffer).map_err(Streamed::Xml)? {
            Event::Start(element) => match element.local_name().as_ref() {
                "c" => {
                    let next = row.cells.last().map_or(0, |(at, _)| at + 1);
                    let attribute = |name| element.try_get_attribute(name).ok().flatten();
                    column = attribute("r")
                        .and_then(|reference| column_of(reference.value.as_bytes()))
                        .unwrap_or(next);
                    is_shared = attribute("t").is_some_and(|kind| kind.value == "s");
                    text.clear();
                }
                "v" | "t" => text.is_open = true,
                _ => {}
            },
            Event::End(element) => match element.local_name().as_ref() {
                "v" | "t" => text.is_open = false,
                "c" if is_shared => {
                    let index = text.written.trim().parse().ok();
                    row.cells
                        .extend(index.map(|index| (column, Cell::Shared(index))));
                    text.clear();
                }
                "c" => row.cells.push((column, Cell::Own(text.take()))),
                "row" => {
                    each(&row).map_err(Streamed::Refused)?;
                    row.cells.clear();
                }
                _ => {}
            },
            Event::Text(content) => text.push(&content.xml10_content()),
            Event::GeneralRef(reference) => text.push_reference(&reference),
            Event::Eof => return Ok(()),
            _ => {}
        }
        buffer.clear();
    }
}

/// The column a cell reference such as `AB12` names, from 0.
fn column_of(reference: &[u8]) -> Option<usize> {
    let letters = reference
        .iter()
        .take_while(|byte| byte.is_ascii_uppercase());
    let number = letters.fold(0usize, |number, letter| {
        number * 26 + usize::from(letter - b'A') + 1
    });
    number.checked_sub(1)
}

/// Text gathered inside the elements that hold it.
#[derive(Default)]
struct Text {
    written: String,
    is_open: bool,
    is_phonetic: bool,
}

impl Text {
    fn clear(&mut self) {
        self.written.clear();
        self.is_open = false;
        self.is_phonetic = false;
    }

    const fn is_kept(&self) -> bool {
        self.is_open && !self.is_phonetic
    }

    fn push(&mut self, content: &str) {
        if self.is_kept() {
            self.written.push_str(content);
        }
    }

    fn push_reference(&mut self, reference: &BytesRef<'_>) {
        if let Some(resolved) = entity(&reference.xml10_content()).filter(|_| self.is_kept()) {
            self.written.push_str(&resolved);
        }
    }

    /// What was gathered, with the xlsx escapes for characters XML cannot
    /// hold (`_x000D_`) turned back into them.
    fn take(&mut self) -> String {
        let text = unescaped(&self.written);
        self.clear();
        text
    }
}

/// `text` with every `_xHHHH_` turned into the character it stands for, as
/// an xlsx writes a carriage return or an underscore that would read as one.
pub(super) fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        let escape = rest.get(at + 2..at + 7);
        let character = escape
            .filter(|escape| escape.is_ascii() && escape.ends_with('_'))
            .and_then(|escape| u32::from_str_radix(&escape[..4], 16).ok())
            .and_then(char::from_u32);
        if let Some(character) = character {
            out.push(character);
            rest = &rest[at + 7..];
        } else {
            out.push_str("_x");
            rest = &rest[at + 2..];
        }
    }
    out.push_str(rest);
    out
}

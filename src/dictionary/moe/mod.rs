//! The Ministry of Education's dictionaries, read from the spreadsheets it
//! publishes them as: 《國語辭典簡編本》, 《重編國語辭典修訂本》 and 《成語典》
//! from their xlsx, and 《臺灣客語辭典》 and 《臺灣台語常用詞辭典》 from
//! their ods.
//!
//! A dictionary is known by its header row and its columns are found by
//! name, so a release that moves a column still reads. The licence forbids
//! changing an entry, so its text is kept as published and only laid out
//! into lines.

mod entry;
mod hakka;
mod ods;
mod sheet;
mod taigi;
pub use taigi::NAME as TAIGI;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use tests::concised_workbook;

use crate::dictionary::error::Error;
use crate::dictionary::import::{Imported, Named};
use crate::dictionary::index::Builder;

use entry::{Entry, Idioms, Words};
use hakka::Hakka;
use taigi::Taigi;

/// What the concised dictionary is called.
pub const CONCISED: &str = "國語辭典簡編本";
/// What the revised dictionary is called.
pub const REVISED: &str = "重編國語辭典修訂本";
/// What the dictionary of idioms is called.
pub const IDIOMS: &str = "成語典";

/// Each dictionary's site, which its credit names.
const CONCISED_SITE: &str = "http://dict.concised.moe.edu.tw/";
const REVISED_SITE: &str = "http://dict.revised.moe.edu.tw/";
const IDIOMS_SITE: &str = "http://dict.idioms.moe.edu.tw/";

/// Imports one of the ministry's dictionaries from its xlsx, the zip that
/// is published in, or its ods.
///
/// # Errors
///
/// [`Error::Unsupported`] if the sheet is none of those this reads, or
/// lacks a column its entries need; otherwise what reading the workbook
/// refused.
pub fn import(file: Named<'_>) -> Result<Imported, Error> {
    let is_ods = ods::is_ods(file.name);
    let release = if is_ods {
        ods::release(file)
    } else {
        dated(file.name).map(str::to_owned)
    };
    let mut read: Option<Workbook> = None;
    let mut each = |sheet: &str, row: &sheet::Row<'_>| match &mut read {
        None if taigi::is_header(sheet, row) => {
            let mut taigi = Taigi::default();
            taigi.push(file.name, sheet, row)?;
            read = Some(Workbook::Taigi(taigi));
            Ok(())
        }
        None => {
            let reading = Reading::from_header(row, file.name, release.as_deref())?;
            read = Some(Workbook::Sheet(sheet.to_owned(), reading));
            Ok(())
        }
        Some(Workbook::Sheet(name, reading)) if name == sheet => reading.push(row),
        Some(Workbook::Sheet(..)) => Ok(()),
        Some(Workbook::Taigi(taigi)) => taigi.push(file.name, sheet, row),
    };
    if is_ods {
        ods::rows(file, &mut each)?;
    } else {
        // An xlsx is read for its one sheet, which goes unnamed.
        sheet::rows(file, |row| each("", row))?;
    }
    match read {
        Some(Workbook::Sheet(_, reading)) => reading.finish(),
        Some(Workbook::Taigi(taigi)) => {
            // The ministry writes the file again each night, so the day it
            // was written is no release, and the credit states none. Its
            // readings are Tâi-lô, whose marks are not pinyin's tones.
            let mut builder = Builder::new(taigi::NAME);
            builder.credit(&credit(taigi::NAME, taigi::SITE, None));
            builder.as_written();
            taigi.finish(builder)
        }
        None => Err(Error::Empty(format!("{} holds no rows", file.name))),
    }
}

/// A workbook as it is read: the one sheet a dictionary is a row an entry
/// in, by its name, or the Taiwanese dictionary's many.
enum Workbook {
    Sheet(String, Reading),
    Taigi(Taigi),
}

/// A dictionary being read: how its rows become entries, the entries, and
/// the readings of polyphones, held back to be added in the ministry's
/// order rather than the sheet's, which is by entry number.
struct Reading {
    layout: Layout,
    builder: Builder,
    polyphones: Vec<Entry>,
}

enum Layout {
    Words(Words),
    Idioms(Idioms),
    Hakka(Hakka),
}

impl Layout {
    /// The dictionary whose columns `find` and `column` find, or why
    /// `file` is none this reads.
    fn of(
        find: &dyn Fn(&str) -> Option<usize>,
        column: &dyn Fn(&str) -> Result<usize, Error>,
        file: &str,
    ) -> Result<Self, Error> {
        let has = |names: &[&str]| names.iter().all(|name| find(name).is_some());
        if has(&["字詞名"]) {
            Ok(Self::Words(Words::from_columns(find, column)?))
        } else if has(&["成語", "主條成語"]) {
            Ok(Self::Idioms(Idioms::from_columns(column)?))
        } else if has(&["詞目", "音讀", "方言點"]) {
            Ok(Self::Hakka(Hakka::from_columns(column)?))
        } else {
            Err(Error::Unsupported(format!(
                "{file} is none of the ministry's dictionaries this reads: \
                 {CONCISED}, {REVISED}, {IDIOMS}, {} or {}",
                hakka::NAME,
                taigi::NAME
            )))
        }
    }

    /// Whether its readings are in something other than pinyin, to be
    /// shown as written: 臺灣客語拼音's digits are tone values.
    const fn is_as_written(&self) -> bool {
        match self {
            Self::Words(_) | Self::Idioms(_) => false,
            Self::Hakka(_) => true,
        }
    }

    /// What the dictionary is called and its site, which its credit names.
    const fn source(&self) -> (&'static str, &'static str) {
        match self {
            Self::Words(words) if words.is_revised() => (REVISED, REVISED_SITE),
            Self::Words(_) => (CONCISED, CONCISED_SITE),
            Self::Idioms(_) => (IDIOMS, IDIOMS_SITE),
            Self::Hakka(_) => (hakka::NAME, hakka::SITE),
        }
    }
}

impl Reading {
    /// The dictionary the header row names, credited with `release`, or
    /// why it is none this reads.
    fn from_header(
        header: &sheet::Row<'_>,
        file: &str,
        release: Option<&str>,
    ) -> Result<Self, Error> {
        let names: Vec<(usize, &str)> = header.cells().collect();
        // The column called `name`, else the first whose name opens with
        // it: the 簡編本 follows one's name with a key to its values.
        let find = |name: &str| {
            let whole = names.iter().find(|(_, held)| held.trim() == name);
            let opening = || names.iter().find(|(_, held)| held.trim().starts_with(name));
            whole.or_else(opening).map(|&(at, _)| at)
        };
        let column = |name: &str| {
            find(name).ok_or_else(|| {
                Error::Unsupported(format!(
                    "{file} has no {name} column, which its entries need"
                ))
            })
        };
        let layout = Layout::of(&find, &column, file)?;
        let (title, site) = layout.source();
        let mut builder = match layout {
            Layout::Hakka(_) => Builder::new(&hakka::name(file)),
            _ => Builder::new(title),
        };
        builder.credit(&credit(title, site, release));
        if layout.is_as_written() {
            builder.as_written();
        }
        Ok(Self {
            layout,
            builder,
            polyphones: Vec::new(),
        })
    }

    fn push(&mut self, row: &sheet::Row<'_>) -> Result<(), Error> {
        let entry = match &self.layout {
            Layout::Words(words) => words.entry(row),
            Layout::Idioms(idioms) => idioms.entry(row),
            Layout::Hakka(hakka) => hakka.entry(row),
        };
        if entry.order > 0 {
            self.polyphones.push(entry);
            return Ok(());
        }
        add(&mut self.builder, entry)
    }

    /// The dictionary, a polyphone's readings added last, by 多音排序: the
    /// index keeps a headword's entries in the order they were added, so
    /// only their order among themselves counts, and the stable sort keeps
    /// the sheet's order on a tie.
    fn finish(mut self) -> Result<Imported, Error> {
        self.polyphones.sort_by_key(|entry| entry.order);
        for entry in self.polyphones {
            add(&mut self.builder, entry)?;
        }
        self.builder.finish()
    }
}

fn add(builder: &mut Builder, entry: Entry) -> Result<(), Error> {
    builder.push([entry.headword.as_str()], Some(&entry.reading), entry.body)
}

/// The release an xlsx's name dates, which is the only version the
/// ministry gives it.
fn dated(file: &str) -> Option<&str> {
    file.split(|character: char| !character.is_ascii_digit())
        .rfind(|run| run.len() == 8)
}

/// The credit each dictionary's licence asks for, with its release where
/// it has one.
fn credit(name: &str, site: &str, release: Option<&str>) -> String {
    let release = release
        .map(|date| format!("（版本編號：{date}）"))
        .unwrap_or_default();
    format!("中華民國教育部（Ministry of Education, R.O.C.）。《{name}》{release}網址：{site}")
}

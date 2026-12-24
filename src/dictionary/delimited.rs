//! Dictionaries published as delimited text: NTI Reader's and Chinese
//! Notes' TSVs, HDIC's 宋本玉篇 and nk2028's 廣韻.
//!
//! A column means something different in each, so whoever fetches a file
//! names its [`Layout`]; a bare `.csv` or `.tsv` is not a format the
//! importer recognises by its name.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::dictionary::entry::{Body, RunKind};
use crate::dictionary::error::Error;
use crate::dictionary::import::{Imported, decoded};
use crate::dictionary::index::{Builder, Dictionary};

/// How a file's columns make entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// NTI Reader's sixteen columns, a headword id's rows being its senses.
    Nti,
    /// The same columns, keeping only the rows Chinese Notes marks as
    /// Literary Chinese.
    NtiLiterary,
    /// HDIC's 宋本玉篇: a character, the book's own form of it, and its
    /// definition.
    Yupian,
    /// nk2028's 廣韻: a row per reading of a character.
    Guangyun,
}

impl Dictionary {
    /// Imports the dictionary `bytes` hold, laid out as `layout` says, and
    /// called `name`.
    ///
    /// # Errors
    ///
    /// [`Error::Encoding`] if the text is not UTF-8, [`Error::Empty`] if no
    /// row makes an entry, or the dictionary would pass 4GB of text.
    pub fn import_delimited(bytes: &[u8], name: &str, layout: Layout) -> Result<Imported, Error> {
        let text = decoded(name, bytes)?;
        let mut builder = Builder::new(name);
        match layout {
            Layout::Nti => nti(&text, false, &mut builder)?,
            Layout::NtiLiterary => nti(&text, true, &mut builder)?,
            Layout::Yupian => yupian(&text, &mut builder)?,
            Layout::Guangyun => guangyun(&text, &mut builder)?,
        }
        builder.finish()
    }
}

/// What NTI's files write for a field with nothing in it.
const NULL: &str = "\\N";

/// The lines of `text` past its `#` lines, each a row.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
}

/// The rows of `text`, split on `separator`.
fn rows(text: &str, separator: char) -> impl Iterator<Item = Vec<&str>> {
    lines(text).map(move |line| line.split(separator).collect())
}

/// The field at `at`, unless it is missing, empty or `\N`.
fn field<'a>(row: &[&'a str], at: usize) -> Option<&'a str> {
    row.get(at)
        .map(|field| field.trim())
        .filter(|field| !field.is_empty() && *field != NULL)
}

// NTI Reader's columns, as its `dictionary-readme.md` gives them.
const NTI_ID: usize = 0;
const NTI_SIMPLIFIED: usize = 1;
const NTI_TRADITIONAL: usize = 2;
const NTI_PINYIN: usize = 3;
const NTI_ENGLISH: usize = 4;
const NTI_GRAMMAR: usize = 5;
const NTI_TOPIC: usize = 9;
const NTI_NOTES: usize = 14;
const NTI_HEADWORD: usize = 15;

/// The English topic Chinese Notes gives its literary rows; the Chinese one
/// carries typos.
const LITERARY: &str = "Literary Chinese";

/// One headword of NTI's: its forms, its reading, and a row per sense.
struct Word<'a> {
    forms: [Option<&'a str>; 2],
    reading: Option<&'a str>,
    senses: Vec<Vec<&'a str>>,
}

/// Reads NTI's rows into an entry per headword id, in the order each was
/// first seen: the traditional form then the simplified, the first row's
/// reading, and each row a sense.
fn nti(text: &str, is_literary: bool, builder: &mut Builder) -> Result<(), Error> {
    let mut words: Vec<Word<'_>> = Vec::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    // Most of Chinese Notes is not literary: its rows are left unsplit.
    let kept = lines(text)
        .filter(|line| !is_literary || line.split('\t').nth(NTI_TOPIC) == Some(LITERARY));
    for row in kept.map(|line| line.split('\t').collect::<Vec<_>>()) {
        let Some(id) = field(&row, NTI_HEADWORD).or_else(|| field(&row, NTI_ID)) else {
            continue;
        };
        match seen.entry(id) {
            Entry::Occupied(at) => words[*at.get()].senses.push(row),
            Entry::Vacant(slot) => {
                slot.insert(words.len());
                words.push(Word {
                    forms: [field(&row, NTI_TRADITIONAL), field(&row, NTI_SIMPLIFIED)],
                    reading: field(&row, NTI_PINYIN),
                    senses: vec![row],
                });
            }
        }
    }
    for word in words {
        let mut body = Body::new();
        for sense in &word.senses {
            body.line(0);
            if let Some(grammar) = field(sense, NTI_GRAMMAR) {
                body.push(RunKind::Label, grammar);
                body.push(RunKind::Plain, " ");
            }
            if let Some(english) = field(sense, NTI_ENGLISH) {
                body.push(RunKind::Plain, english);
            }
            if let Some(notes) = field(sense, NTI_NOTES) {
                body.line(1);
                body.push(RunKind::Plain, notes);
            }
        }
        builder.push(word.forms.into_iter().flatten(), word.reading, body)?;
    }
    Ok(())
}

// 宋本玉篇's columns, as its header row names them.
const YUPIAN_HEADER: &str = "SYID";
const YUPIAN_ENTRY: usize = 3;
const YUPIAN_ORIGINAL: usize = 4;
const YUPIAN_DEFINITION: usize = 5;

/// Reads 宋本玉篇 into an entry per row, found under the character and the
/// book's own form of it, its definition the body.
fn yupian(text: &str, builder: &mut Builder) -> Result<(), Error> {
    for row in rows(text, '\t') {
        if row.first() == Some(&YUPIAN_HEADER) {
            continue;
        }
        let mut body = Body::new();
        if let Some(definition) = field(&row, YUPIAN_DEFINITION) {
            body.line(0);
            body.push(RunKind::Plain, definition);
        }
        let forms = [field(&row, YUPIAN_ENTRY), field(&row, YUPIAN_ORIGINAL)];
        builder.push(forms.into_iter().flatten(), None, body)?;
    }
    Ok(())
}

// 廣韻's columns, as its header row names them.
const GUANGYUN_HEADER: &str = "小韻號";
const GUANGYUN_STATUS: usize = 3;
const GUANGYUN_FANQIE: usize = 4;
const GUANGYUN_DIRECT: usize = 5;
const GUANGYUN_CHARACTER: usize = 6;
const GUANGYUN_NOTE: usize = 7;
const GUANGYUN_GLOSS: usize = 8;
const GUANGYUN_SHARES: usize = 9;

/// What 釋義參照 says of a row whose gloss is the next row's.
const SHARES_BELOW: &str = "下";

/// Reads 廣韻 into an entry per row, in the book's order: the character
/// cleaned of its editors' marks, the 反切 and 音韻地位 as its reading, and
/// the gloss, a row marked `下` taking the next row's.
fn guangyun(text: &str, builder: &mut Builder) -> Result<(), Error> {
    let rows: Vec<Vec<&str>> = rows(text, ',')
        .filter(|row| row.first() != Some(&GUANGYUN_HEADER))
        .collect();
    for (at, row) in rows.iter().enumerate() {
        let Some(character) = field(row, GUANGYUN_CHARACTER) else {
            continue;
        };
        let gloss = field(row, GUANGYUN_GLOSS).or_else(|| {
            (field(row, GUANGYUN_SHARES) == Some(SHARES_BELOW))
                .then(|| {
                    rows[at + 1..]
                        .iter()
                        .find_map(|below| field(below, GUANGYUN_GLOSS))
                })
                .flatten()
        });
        let mut body = Body::new();
        for (kind, said) in [
            (RunKind::Plain, gloss),
            (RunKind::Label, field(row, GUANGYUN_NOTE)),
        ] {
            if let Some(said) = said {
                body.line(0);
                body.push(kind, said);
            }
        }
        let forms = characters(character);
        let reading = sound(row);
        builder.push(forms.iter().map(String::as_str), reading.as_deref(), body)?;
    }
    Ok(())
}

/// How 廣韻 reads a row: its 反切, or where it has none its 直音, then its
/// 音韻地位.
fn sound(row: &[&str]) -> Option<String> {
    let spelled = field(row, GUANGYUN_FANQIE)
        .map(|fanqie| format!("{fanqie}切"))
        .or_else(|| field(row, GUANGYUN_DIRECT).map(str::to_owned));
    let status = field(row, GUANGYUN_STATUS);
    match (spelled, status) {
        (Some(spelled), Some(status)) => Some(format!("{spelled} {status}")),
        (spelled, status) => spelled.or_else(|| status.map(str::to_owned)),
    }
}

/// A 字頭 as the characters it is found under. `X〈Y〉` is X as printed and
/// Y as the editors corrected it, the correction first; `｛X｝`, marked for
/// deletion, and `［X］`, supplied, are X.
fn characters(written: &str) -> Vec<String> {
    let unmarked = |text: &str| -> String {
        text.chars()
            .filter(|character| !matches!(character, '｛' | '｝' | '［' | '］'))
            .collect()
    };
    if let Some((printed, rest)) = written.split_once('〈') {
        let corrected = rest
            .split_once('〉')
            .map_or(rest, |(corrected, _)| corrected);
        return vec![unmarked(corrected), unmarked(printed)];
    }
    vec![unmarked(written)]
}

#[cfg(test)]
mod tests;

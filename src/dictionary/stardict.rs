//! `StarDict`: an `.ifo` naming the dictionary, an `.idx` of headwords and
//! where each entry sits, a `.dict` of entries, and an optional `.syn` of
//! further headwords. Every text in them is UTF-8, which the format
//! requires.

use std::collections::HashMap;

use crate::dictionary::entry::{Body, RunKind};
use crate::dictionary::error::Error;
use crate::dictionary::html;
use crate::dictionary::import::{Imported, Named, unpacked, utf8};
use crate::dictionary::index::Builder;

/// What an `.ifo` file starts with.
const MAGIC: &str = "StarDict's dict ifo file";

/// What the file naming the set ends in.
const IFO: &str = ".ifo";
/// What the headword index ends in, packed or not.
const INDEX: [&str; 2] = [".idx", ".idx.gz"];
/// What the entries end in, packed or not.
const ENTRIES: [&str; 2] = [".dict", ".dict.dz"];
/// What the further headwords end in, packed or not.
const SYNONYMS: [&str; 2] = [".syn", ".syn.dz"];

/// Imports the dictionary `ifo` names, finding its other files in `files`.
pub(crate) fn import(ifo: Named<'_>, files: &[Named<'_>]) -> Result<Imported, Error> {
    let described = Info::parse(&utf8(ifo.name, ifo.bytes)?, ifo.name)?;
    let stem = &ifo.name[..ifo.name.len() - IFO.len()];
    let index = unpacked(sibling(files, stem, &INDEX)?)?;
    let entries = unpacked(sibling(files, stem, &ENTRIES)?)?;
    let synonyms = match sibling(files, stem, &SYNONYMS) {
        Ok(file) => Some(unpacked(file)?),
        Err(_) => None,
    };

    let words = indexed(&index, described.offset_bytes, ifo.name)?;
    let mut alternates: HashMap<u32, Vec<&str>> = HashMap::new();
    if let Some(synonyms) = &synonyms {
        for (word, target) in synonymous(synonyms, ifo.name)? {
            alternates.entry(target).or_default().push(word);
        }
    }

    let mut dictionary = Builder::new(&described.name);
    if let Some(credit) = &described.credit {
        dictionary.credit(credit);
    }
    for (at, word) in words.iter().enumerate() {
        let record = entries
            .get(word.offset..word.offset + word.size)
            .ok_or_else(|| {
                Error::Unreadable(format!(
                    "{}: the entry for {} lies outside its .dict",
                    ifo.name, word.headword
                ))
            })?;
        let (reading, body) = fields(record, described.types.as_deref());
        let headwords = std::iter::once(word.headword)
            .chain(alternates.get(&(at as u32)).into_iter().flatten().copied());
        dictionary.push(headwords, reading.as_deref(), body)?;
    }
    dictionary.finish()
}

/// What the `.ifo` says.
struct Info {
    name: String,
    offset_bytes: usize,
    /// `sametypesequence`, a type a field.
    types: Option<Vec<char>>,
    /// Whom the `.ifo` credits it to.
    credit: Option<String>,
}

impl Info {
    fn parse(text: &str, file: &str) -> Result<Self, Error> {
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(MAGIC) {
            return Err(Error::Unreadable(format!("{file} is not a StarDict .ifo")));
        }
        let fields: HashMap<&str, &str> = lines
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.trim(), value.trim()))
            .collect();
        let offset_bytes = match fields.get("idxoffsetbits").copied() {
            None | Some("32") => 4,
            Some("64") => 8,
            Some(other) => {
                return Err(Error::Unsupported(format!(
                    "{file} states {other}-bit offsets; StarDict has 32 and 64"
                )));
            }
        };
        let types = fields
            .get("sametypesequence")
            .map(|types| (*types).to_owned());
        if let Some(types) = &types
            && !types.chars().any(is_read)
        {
            return Err(Error::Unsupported(format!(
                "{file} holds only entries of types {types}, none of them text this reads"
            )));
        }
        Ok(Self {
            name: fields
                .get("bookname")
                .map_or_else(|| file.to_owned(), |name| (*name).to_owned()),
            offset_bytes,
            types: types.map(|types| types.chars().collect()),
            credit: credit(&fields),
        })
    }
}

/// Whom an `.ifo`'s `fields` credit the dictionary to: its `author` and
/// `website`, those it fills, or else its description's first sentence,
/// stripped of markup and its entities decoded; none where it says nothing
/// of either.
fn credit(fields: &HashMap<&str, &str>) -> Option<String> {
    let given: Vec<&str> = ["author", "website"]
        .into_iter()
        .filter_map(|key| fields.get(key).copied())
        .filter(|value| !value.is_empty())
        .collect();
    if !given.is_empty() {
        return Some(given.join("; "));
    }
    let described = html::entities(&stripped(fields.get("description")?));
    let end = described
        .char_indices()
        .find(|(_, character)| matches!(character, '.' | '。'))
        .map_or(described.len(), |(at, stop)| at + stop.len_utf8());
    let sentence = described[..end].trim();
    Some(sentence.to_owned()).filter(|sentence| !sentence.is_empty())
}

/// `text` with its tags taken out, a `<br>` read as a space.
fn stripped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            rest = &rest[open..];
            break;
        };
        out.push(' ');
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `other` is another file of the dictionary `picked` is one of,
/// which only a `StarDict` set has: its parts beside each other, sharing a
/// stem.
#[must_use]
pub fn is_companion(picked: &str, other: &str) -> bool {
    match (stem_of_part(picked), stem_of_part(other)) {
        (Some(picked), Some(other)) => picked.eq_ignore_ascii_case(other),
        _ => false,
    }
}

/// A part's name less the extension that makes it one.
fn stem_of_part(name: &str) -> Option<&str> {
    let parts = [IFO]
        .into_iter()
        .chain(INDEX)
        .chain(ENTRIES)
        .chain(SYNONYMS);
    parts.into_iter().find_map(|part| {
        let at = name.len().checked_sub(part.len())?;
        name.get(at..)
            .filter(|end| end.eq_ignore_ascii_case(part))
            .and_then(|_| name.get(..at))
    })
}

/// The file beside `stem` with one of `extensions`.
fn sibling<'a>(files: &[Named<'a>], stem: &str, extensions: &[&str]) -> Result<Named<'a>, Error> {
    files
        .iter()
        .copied()
        .find(|file| {
            extensions.iter().any(|extension| {
                file.name
                    .eq_ignore_ascii_case(&format!("{stem}{extension}"))
            })
        })
        .ok_or_else(|| {
            Error::Unreadable(format!(
                "{stem}.ifo needs its {} beside it",
                extensions.join(" or ")
            ))
        })
}

/// One headword of the `.idx`, and where its entry is.
struct Word<'a> {
    headword: &'a str,
    offset: usize,
    size: usize,
}

fn indexed<'a>(index: &'a [u8], offset_bytes: usize, file: &str) -> Result<Vec<Word<'a>>, Error> {
    records(index, offset_bytes + 4, file, ".idx").map(|records| {
        records
            .into_iter()
            .map(|(headword, numbers)| {
                let (offset, size) = numbers.split_at(offset_bytes);
                Word {
                    headword,
                    offset: big_endian(offset),
                    size: big_endian(size),
                }
            })
            .collect()
    })
}

fn synonymous<'a>(synonyms: &'a [u8], file: &str) -> Result<Vec<(&'a str, u32)>, Error> {
    records(synonyms, 4, file, ".syn").map(|records| {
        records
            .into_iter()
            .map(|(word, target)| (word, big_endian(target) as u32))
            .collect()
    })
}

/// The records of an `.idx` or `.syn` file: a word ending at a NUL, then
/// `trailer` bytes of numbers.
fn records<'a>(
    bytes: &'a [u8],
    trailer: usize,
    file: &str,
    part: &str,
) -> Result<Vec<(&'a str, &'a [u8])>, Error> {
    let damaged = || Error::Unreadable(format!("{file}: its {part} ends inside an entry"));
    let mut found = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let end = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(damaged)?;
        let word = std::str::from_utf8(&rest[..end]).map_err(|error| Error::Encoding {
            file: format!("{file} ({part})"),
            at: bytes.len() - rest.len() + error.valid_up_to(),
        })?;
        let numbers = rest.get(end + 1..end + 1 + trailer).ok_or_else(damaged)?;
        found.push((word, numbers));
        rest = &rest[end + 1 + trailer..];
    }
    Ok(found)
}

fn big_endian(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0_usize, |number, &byte| (number << 8) | usize::from(byte))
}

/// Whether a field of this type is text an entry is made of.
const fn is_read(kind: char) -> bool {
    matches!(kind, 'm' | 't' | 'y' | 'h' | 'g' | 'x')
}

/// An entry's reading and body, from its fields: in the order
/// `sametypesequence` gives, or each led by its type where it gives none.
fn fields(record: &[u8], kinds: Option<&[char]>) -> (Option<String>, Body) {
    let mut reading = None;
    let mut body = Body::new();
    let mut rest = record;
    let mut at = 0;
    while !rest.is_empty() {
        let kind = if let Some(kinds) = kinds {
            let Some(&kind) = kinds.get(at) else {
                break;
            };
            kind
        } else {
            let kind = char::from(rest[0]);
            rest = &rest[1..];
            kind
        };
        let is_last = kinds.as_ref().is_some_and(|kinds| at + 1 == kinds.len());
        let (field, after) = split_field(rest, kind, is_last);
        rest = after;
        at += 1;
        let Ok(text) = std::str::from_utf8(field) else {
            continue;
        };
        body.line(0);
        match kind {
            't' | 'y' => reading = Some(text.trim().to_owned()),
            'm' => body.push(RunKind::Plain, text),
            'h' => html::read(text, &mut body),
            'g' | 'x' => html::read(&with_breaks(text), &mut body),
            _ => {}
        }
    }
    (reading, body)
}

/// Pango's markup or XDXF with its lines marked as HTML marks them: a newline
/// in either starts a line, where HTML reads one as a space, and a tab after
/// it sets that line in under the one above.
fn with_breaks(text: &str) -> String {
    text.replace("\n\t", r#"<br style="margin-left:1em">"#)
        .replace('\n', "<br>")
}

/// One field and what follows it: a lowercase type is text ending at a NUL,
/// an uppercase one a size and its bytes, and the last field of a
/// `sametypesequence` entry runs to the entry's end.
fn split_field(rest: &[u8], kind: char, is_last: bool) -> (&[u8], &[u8]) {
    if is_last {
        return (rest, &[]);
    }
    if kind.is_ascii_lowercase() {
        return rest
            .iter()
            .position(|&byte| byte == 0)
            .map_or((rest, &[][..]), |end| (&rest[..end], &rest[end + 1..]));
    }
    let size = rest.get(..4).map_or(rest.len(), big_endian);
    let field_end = (4 + size).min(rest.len());
    (&rest[4.min(rest.len())..field_end], &rest[field_end..])
}

#[cfg(test)]
mod tests;

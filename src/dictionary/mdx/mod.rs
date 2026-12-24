//! `MDict`'s `.mdx`, version 2: a UTF-16 XML header, a section of key blocks
//! naming each headword and where its record starts, and a section of
//! record blocks, each zlib-compressed.
//!
//! The key-block info table between the two is never read. It is the only
//! part `Encrypted="2"` scrambles, and each zlib key block ends where its
//! stream ends, so the blocks are walked one after another instead.

use std::collections::HashMap;
use std::io::Read;

use flate2::bufread::ZlibDecoder;

use crate::dictionary::entry::Body;
use crate::dictionary::error::Error;
use crate::dictionary::html;
use crate::dictionary::import::{Imported, Named, stem, utf8, utf16};
use crate::dictionary::index::Builder;

/// What a record pointing at another headword starts with.
const LINK: &str = "@@@LINK=";
/// The block compression this reads: zlib.
const ZLIB: u8 = 2;
/// The engine version whose layout this reads.
const ENGINE: f32 = 2.0;

/// Imports an `.mdx` file.
pub(crate) fn import(file: Named<'_>) -> Result<Imported, Error> {
    let mut reading = Reading::new(file);
    let length = reading.u32()? as usize;
    let header = utf16(file.name, reading.take(length)?, u16::from_le_bytes)?;
    reading.take(4)?;
    let header = Header::parse(&header, file.name)?;

    let blocks = reading.u64()?;
    let _entries = reading.u64()?;
    let _info_length = reading.u64()?;
    let info_size = reading.u64()?;
    let blocks_size = reading.u64()?;
    reading.take(4)?;
    reading.take(info_size)?;
    let keys = keys(reading.take(blocks_size)?, blocks, &header, file)?;
    let records = records(&mut reading, file.name)?;
    entries(&keys, &records, &header, file.name)
}

/// What the header says, of what this needs.
struct Header {
    title: String,
    is_wide: bool,
    styles: Option<HashMap<String, (String, String)>>,
}

impl Header {
    fn parse(xml: &str, file: &str) -> Result<Self, Error> {
        let version = attribute(xml, "GeneratedByEngineVersion")
            .and_then(|version| version.trim().parse::<f32>().ok())
            .unwrap_or(0.0);
        if version < ENGINE {
            return Err(Error::Unsupported(format!(
                "{file} is an MDict {version} file, and this reads version 2"
            )));
        }
        let encrypted = attribute(xml, "Encrypted").unwrap_or_default();
        if !matches!(encrypted.trim(), "" | "0" | "No" | "2") {
            return Err(Error::Unsupported(format!(
                "{file} is encrypted with a registration key (Encrypted=\"{encrypted}\")"
            )));
        }
        let encoding = attribute(xml, "Encoding")
            .unwrap_or_default()
            .to_uppercase();
        let is_wide = match encoding.trim() {
            "" | "UTF-8" | "UTF8" => false,
            "UTF-16" | "UTF16" => true,
            other => {
                return Err(Error::Unsupported(format!(
                    "{file} is encoded in {other}; this reads UTF-8 and UTF-16"
                )));
            }
        };
        let is_compact = ["Compact", "Compat"]
            .into_iter()
            .any(|name| attribute(xml, name).is_some_and(|value| value == "Yes"));
        let styles = is_compact.then(|| styles(&attribute(xml, "StyleSheet").unwrap_or_default()));
        Ok(Self {
            title: attribute(xml, "Title")
                .filter(|title| !title.trim().is_empty() && title != "Title (No HTML code allowed)")
                .unwrap_or_else(|| stem(file).to_owned()),
            is_wide,
            styles,
        })
    }
}

/// An attribute of the header's one element, its entities decoded.
fn attribute(xml: &str, name: &str) -> Option<String> {
    html::attribute(xml, &name.to_ascii_lowercase()).map(html::entities)
}

/// A compact style sheet: a number, then the text it opens with, then the
/// text it closes with, a line each.
fn styles(sheet: &str) -> HashMap<String, (String, String)> {
    let lines: Vec<&str> = sheet
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    lines
        .chunks(3)
        .filter(|chunk| chunk.len() == 3)
        .map(|chunk| {
            (
                chunk[0].trim().to_owned(),
                (chunk[1].to_owned(), chunk[2].to_owned()),
            )
        })
        .collect()
}

/// A compact record, its `` `N` `` codes written as the style sheet's tags.
fn expanded(record: &str, styles: &HashMap<String, (String, String)>) -> String {
    let mut out = String::with_capacity(record.len() * 2);
    let mut closing = "";
    for (at, part) in record.split('`').enumerate() {
        let is_code =
            at % 2 == 1 && !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        if is_code {
            out.push_str(closing);
            let (open, close) = styles
                .get(part)
                .map_or(("", ""), |(open, close)| (open.as_str(), close.as_str()));
            out.push_str(open);
            closing = close;
        } else {
            if at % 2 == 1 {
                out.push('`');
            }
            out.push_str(part);
        }
    }
    out.push_str(closing);
    out
}

/// The file being read from the front.
struct Reading<'a> {
    file: Named<'a>,
    rest: &'a [u8],
}

impl<'a> Reading<'a> {
    const fn new(file: Named<'a>) -> Self {
        Self {
            file,
            rest: file.bytes,
        }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        if self.rest.len() < length {
            return Err(Error::Unreadable(format!("{} ends early", self.file.name)));
        }
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        Ok(taken)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> Result<usize, Error> {
        let bytes = self.take(8)?;
        let mut number = [0; 8];
        number.copy_from_slice(bytes);
        usize::try_from(u64::from_be_bytes(number)).map_err(|_| {
            Error::Unreadable(format!(
                "{} states a size past this machine's",
                self.file.name
            ))
        })
    }
}

/// A block's bytes, decompressed, and how many bytes of `stored` it took.
fn block(stored: &[u8], file: &str) -> Result<(Vec<u8>, usize), Error> {
    let damaged = || Error::Unreadable(format!("{file} has a damaged block"));
    let kind = *stored.first().ok_or_else(damaged)?;
    if kind != ZLIB || stored.get(1..4) != Some(&[0, 0, 0]) {
        return Err(Error::Unsupported(format!(
            "{file} has a block compressed as type {kind}; this reads zlib (type 2)"
        )));
    }
    let body = stored.get(8..).ok_or_else(damaged)?;
    let mut decoder = ZlibDecoder::new(body);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out).map_err(|_| damaged())?;
    let left = decoder.into_inner().len();
    Ok((out, stored.len() - left))
}

/// Every key, as the record offset it starts at and its headword.
fn keys(
    mut blocks: &[u8],
    count: usize,
    header: &Header,
    file: Named<'_>,
) -> Result<Vec<(usize, String)>, Error> {
    let mut keys = Vec::new();
    for _ in 0..count {
        let (keyed, used) = block(blocks, file.name)?;
        blocks = &blocks[used..];
        let mut reading = Reading { file, rest: &keyed };
        while reading.rest.len() > 8 {
            let offset = reading.u64()?;
            let (text, after) = terminated(reading.rest, header.is_wide);
            keys.push((offset, decode(text, header.is_wide, file.name)?));
            reading.rest = after;
        }
    }
    Ok(keys)
}

/// Text up to its terminator, one NUL byte or, in UTF-16, one NUL unit.
fn terminated(bytes: &[u8], is_wide: bool) -> (&[u8], &[u8]) {
    let end = if is_wide {
        bytes
            .chunks(2)
            .position(|unit| unit == [0, 0])
            .map(|unit| unit * 2)
    } else {
        bytes.iter().position(|&byte| byte == 0)
    };
    let terminator = if is_wide { 2 } else { 1 };
    end.map_or((bytes, &[][..]), |end| {
        (&bytes[..end], &bytes[end + terminator..])
    })
}

fn decode(bytes: &[u8], is_wide: bool, file: &str) -> Result<String, Error> {
    if is_wide {
        utf16(file, bytes, u16::from_le_bytes)
    } else {
        utf8(file, bytes)
    }
}

/// Every record block, decompressed and joined.
fn records(reading: &mut Reading<'_>, file: &str) -> Result<Vec<u8>, Error> {
    let count = reading.u64()?;
    let _entries = reading.u64()?;
    let info_size = reading.u64()?;
    let _blocks_size = reading.u64()?;
    let mut sizes = Reading {
        file: reading.file,
        rest: reading.take(info_size)?,
    };
    let mut blocks = Vec::with_capacity(count);
    for _ in 0..count {
        blocks.push((sizes.u64()?, sizes.u64()?));
    }
    let mut records =
        Vec::with_capacity(blocks.iter().map(|&(_, decompressed)| decompressed).sum());
    for (compressed, decompressed) in blocks {
        let (block, _) = block(reading.take(compressed)?, file)?;
        if block.len() != decompressed {
            return Err(Error::Unreadable(format!(
                "{file} has a record block of the wrong size"
            )));
        }
        records.extend_from_slice(&block);
    }
    Ok(records)
}

/// Each key's record, as an entry; a record that links to another headword
/// makes its key one more headword of that one.
fn entries(
    keys: &[(usize, String)],
    records: &[u8],
    header: &Header,
    file: &str,
) -> Result<Imported, Error> {
    let mut starts: Vec<usize> = keys.iter().map(|&(offset, _)| offset).collect();
    starts.sort_unstable();
    starts.dedup();
    let end_of = |offset: usize| {
        let next = starts.partition_point(|&start| start <= offset);
        starts.get(next).copied().unwrap_or(records.len())
    };

    let mut texts: Vec<(&str, String)> = Vec::with_capacity(keys.len());
    let mut links: HashMap<String, Vec<&str>> = HashMap::new();
    for (offset, key) in keys {
        let record = records.get(*offset..end_of(*offset)).ok_or_else(|| {
            Error::Unreadable(format!("{file}: the record for {key} lies outside it"))
        })?;
        let text = decode(record, header.is_wide, file)?;
        let text = text.trim_end_matches(['\0', '\r', '\n']);
        match text.strip_prefix(LINK) {
            Some(target) => links.entry(target.trim().to_owned()).or_default().push(key),
            None => texts.push((key, text.to_owned())),
        }
    }

    let mut dictionary = Builder::new(&header.title);
    let mut linked = std::collections::HashSet::new();
    for (key, text) in texts {
        let html = match &header.styles {
            Some(styles) => expanded(&text, styles),
            None => text,
        };
        let mut body = Body::new();
        html::read(&html, &mut body);
        let alternates = linked
            .insert(key)
            .then(|| links.get(key))
            .flatten()
            .into_iter()
            .flatten()
            .copied();
        dictionary.push(std::iter::once(key).chain(alternates), None, body)?;
    }
    dictionary.finish()
}

#[cfg(test)]
mod tests;

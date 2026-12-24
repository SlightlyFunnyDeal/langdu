//! Importing a dictionary from the files it arrived as, in whichever of the
//! formats they are.

use std::io::Read;

use flate2::read::MultiGzDecoder;

use crate::dictionary::error::Error;
use crate::dictionary::index::Dictionary;
use crate::dictionary::{archive, cedict, dsl, mdx, moe, stardict};

/// One file of a dictionary, as its name and its bytes: the frontend reads
/// the file, and the name is what picks the format.
#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    /// The file's name, with its extension.
    pub name: &'a str,
    /// What it holds.
    pub bytes: &'a [u8],
}

/// A dictionary imported, and how many of its entries were skipped as
/// ragged.
#[derive(Debug)]
pub struct Imported {
    /// The dictionary.
    pub dictionary: Dictionary,
    /// Entries with no headword or no body, left out rather than refused.
    pub skipped: usize,
}

impl Dictionary {
    /// Imports a dictionary from its files, in whichever format the first
    /// file whose extension names one is in: `.u8`/`.txt` for CC-CEDICT's
    /// line format, `.dsl`/`.dsl.dz`, a `StarDict` `.ifo` beside its `.idx`
    /// and `.dict` or a `.zip` or `.tar.bz2` holding one set, `.mdx`, or one
    /// of the Ministry of Education's dictionaries as its `.xlsx`, the `.zip`
    /// that is published in, or its `.ods`. `name` overrides the name the
    /// file gives.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] if no file is in a format this reads, or is a
    /// variant of one it does not; otherwise what the importer refused.
    pub fn import(files: &[Named<'_>], name: Option<&str>) -> Result<Imported, Error> {
        let format = files
            .iter()
            .find_map(|file| Format::of(file.name).map(|format| (format, file)));
        let Some((format, file)) = format else {
            return Err(Error::Unsupported(format!(
                "none of {} is a dictionary this reads: CC-CEDICT text (.u8, .txt), \
                 DSL (.dsl, .dsl.dz), StarDict (.ifo with .idx and .dict, or zipped or in \
                 a .tar.bz2), MDict (.mdx) or the Ministry of Education's spreadsheets (.xlsx, \
                 the .zip one comes in, or .ods)",
                names(files)
            )));
        };
        let mut imported = match format {
            Format::Cedict => cedict::cedict(file.bytes, stem(file.name))?,
            Format::Dsl => dsl::import(*file)?,
            Format::StarDict => stardict::import(*file, files)?,
            Format::Mdx => mdx::import(*file)?,
            Format::Moe => moe::import(*file)?,
            Format::Zip => archive::zip(*file)?,
            Format::TarBz2 => archive::tar_bz2(*file)?,
        };
        if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
            imported.dictionary.rename(name);
        }
        Ok(imported)
    }
}

/// The formats a file's name can say it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Cedict,
    Dsl,
    StarDict,
    Mdx,
    Moe,
    Zip,
    TarBz2,
}

impl Format {
    fn of(name: &str) -> Option<Self> {
        let lower = name.to_lowercase();
        if lower.ends_with("_abrv.dsl") || lower.ends_with("_abrv.dsl.dz") {
            return None;
        }
        [
            (".u8", Self::Cedict),
            (".txt", Self::Cedict),
            (".dsl", Self::Dsl),
            (".dsl.dz", Self::Dsl),
            (".ifo", Self::StarDict),
            (".mdx", Self::Mdx),
            (".xlsx", Self::Moe),
            (".ods", Self::Moe),
            (".zip", Self::Zip),
            (".tar.bz2", Self::TarBz2),
        ]
        .into_iter()
        .find_map(|(extension, format)| lower.ends_with(extension).then_some(format))
    }
}

/// Whether `name` is the file a dictionary is imported by: one whose
/// extension names a format this reads.
#[must_use]
pub fn is_dictionary_file(name: &str) -> bool {
    Format::of(name).is_some()
}

fn names(files: &[Named<'_>]) -> String {
    files
        .iter()
        .map(|file| file.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A file's name without its directory or its extensions.
pub(crate) fn stem(name: &str) -> &str {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    file.split('.')
        .next()
        .filter(|stem| !stem.is_empty())
        .unwrap_or(file)
}

/// A file's bytes, gunzipped where its name ends `.dz` or `.gz`: dictzip is
/// gzip with an index in its header, and reads as gzip.
pub(crate) fn unpacked(file: Named<'_>) -> Result<Vec<u8>, Error> {
    let is_packed = std::path::Path::new(file.name)
        .extension()
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("dz") || extension.eq_ignore_ascii_case("gz")
        });
    if !is_packed {
        return Ok(file.bytes.to_vec());
    }
    let mut bytes = Vec::new();
    MultiGzDecoder::new(file.bytes)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            Error::Unreadable(format!("{} will not decompress: {error}", file.name))
        })?;
    Ok(bytes)
}

/// Text in the encoding its byte-order mark names, or UTF-8 without one,
/// or UTF-16LE where the bytes look like it: DSL files are UTF-16LE by
/// custom, often with no mark.
pub(crate) fn decoded(name: &str, bytes: &[u8]) -> Result<String, Error> {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => utf8(name, rest),
        [0xFF, 0xFE, rest @ ..] => utf16(name, rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(name, rest, u16::from_be_bytes),
        [_, 0, ..] if bytes.len().is_multiple_of(2) => utf16(name, bytes, u16::from_le_bytes),
        _ => utf8(name, bytes),
    }
}

pub(crate) fn utf8(name: &str, bytes: &[u8]) -> Result<String, Error> {
    String::from_utf8(bytes.to_vec()).map_err(|error| Error::Encoding {
        file: name.to_owned(),
        at: error.utf8_error().valid_up_to(),
    })
}

pub(crate) fn utf16(name: &str, bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Result<String, Error> {
    let (units, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(Error::Encoding {
            file: name.to_owned(),
            at: bytes.len() - 1,
        });
    }
    let units = units.iter().map(|&pair| unit(pair));
    let mut text = String::with_capacity(bytes.len());
    for (at, decoded) in char::decode_utf16(units).enumerate() {
        let character = decoded.map_err(|_| Error::Encoding {
            file: name.to_owned(),
            at: at * 2,
        })?;
        text.push(character);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_in_no_format_this_reads_is_refused_by_name() {
        let error = Dictionary::import(
            &[Named {
                name: "dictionary.pqb",
                bytes: b"SQLite format 3",
            }],
            None,
        )
        .expect_err("not a format this reads");
        let Error::Unsupported(reason) = error else {
            panic!("expected a refusal");
        };
        assert!(reason.contains("dictionary.pqb"), "{reason}");
    }

    #[test]
    fn a_cedict_file_takes_its_name_from_the_file_unless_one_is_given() {
        let file = Named {
            name: "dir/HanDeDict.u8",
            bytes: "天氣 天气 [tian1 qi4] /Wetter/\n".as_bytes(),
        };
        let named = Dictionary::import(&[file], None).expect("it imports");
        assert_eq!(named.dictionary.name(), "HanDeDict");
        let renamed = Dictionary::import(&[file], Some("德文")).expect("it imports");
        assert_eq!(renamed.dictionary.name(), "德文");
    }

    #[test]
    fn an_abbreviations_file_is_not_taken_for_the_dictionary() {
        assert_eq!(Format::of("ABC_abrv.dsl.dz"), None);
        assert_eq!(Format::of("ABC.dsl.dz"), Some(Format::Dsl));
    }

    #[test]
    fn text_decodes_by_its_mark_or_its_shape() {
        let little: Vec<u8> = "天氣".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = "天氣".encode_utf16().flat_map(u16::to_be_bytes).collect();
        let marked_little = [&[0xFF, 0xFE][..], &little].concat();
        let marked_big = [&[0xFE, 0xFF][..], &big].concat();
        let ascii16: Vec<u8> = "#NAME".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for bytes in [
            marked_little,
            marked_big,
            "\u{feff}天氣".as_bytes().to_vec(),
            "天氣".as_bytes().to_vec(),
        ] {
            assert_eq!(decoded("f", &bytes).expect("it decodes"), "天氣");
        }
        assert_eq!(decoded("f", &ascii16).expect("it decodes"), "#NAME");
    }

    #[test]
    fn text_in_no_encoding_is_refused_where_it_stops() {
        let error = decoded("broken.dsl", b"ab\xff").expect_err("not UTF-8");
        assert!(matches!(error, Error::Encoding { at: 2, .. }), "{error}");
    }
}

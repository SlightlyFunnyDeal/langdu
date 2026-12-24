//! A dictionary as a file: its records and their offsets, written once and
//! read back without parsing the source again.

use std::io::{Read, Seek, SeekFrom};

use crate::dictionary::entry::FIELD;
use crate::dictionary::error::Error;
use crate::dictionary::index::Dictionary;

/// What a compiled dictionary starts with, and the layout version after it.
const MAGIC: &[u8; 8] = b"LANGDUDC";
const VERSION: u32 = 3;
/// The layout before a dictionary kept its flags, which still reads, with
/// none set.
const UNFLAGGED: u32 = 2;
/// The layout before a dictionary kept its credit, which still reads, with
/// none.
const UNCREDITED: u32 = 1;
/// The flag of a dictionary whose readings are not pinyin.
const AS_WRITTEN: u8 = 1;

impl Dictionary {
    /// The dictionary as a file, which [`Dictionary::from_compiled`] reads
    /// back without parsing the source again.
    #[must_use]
    pub fn compiled(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.text.len() + self.starts.len() * 4 + 64);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        let credit = self.credit.as_deref().unwrap_or_default();
        write_field(&mut bytes, self.name().as_bytes());
        write_field(&mut bytes, credit.as_bytes());
        bytes.push(if self.is_as_written { AS_WRITTEN } else { 0 });
        write_field(&mut bytes, self.text.as_bytes());
        bytes.extend_from_slice(&(self.starts.len() as u32).to_le_bytes());
        for start in &self.starts {
            bytes.extend_from_slice(&start.to_le_bytes());
        }
        bytes
    }

    /// Reads a compiled dictionary.
    ///
    /// The file is the reader's own disk, not this module's output, so every
    /// offset is checked against the text before it is used. The bytes are
    /// taken rather than borrowed: the text is made of them in place, so a
    /// dictionary costs its file once rather than twice.
    ///
    /// # Errors
    ///
    /// [`Error::Compiled`] if the file is not one, was written by another
    /// version of this module, or does not describe itself.
    pub fn from_compiled(mut bytes: Vec<u8>) -> Result<Self, Error> {
        let whole = bytes.len();
        let mut reading = Compiled { bytes: &bytes };
        let (name, credit, flags, length) = reading.preamble()?;
        let text_start = whole - reading.bytes.len();
        reading.take(length)?;
        let count = reading.number()? as usize;
        if count < 2 || reading.bytes.len() != count * 4 {
            return Err(compiled("its entry table is not the length it states"));
        }
        let starts: Vec<u32> = reading
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&chunk| u32::from_le_bytes(chunk))
            .collect();
        bytes.truncate(text_start + length);
        bytes.drain(..text_start);
        let text = String::from_utf8(bytes).map_err(|_| compiled("its text is not UTF-8"))?;
        check_records(&text, &starts)?;
        let mut dictionary = Self::indexed(name, text, starts)?;
        dictionary.credit = credit;
        dictionary.is_as_written = flags & AS_WRITTEN != 0;
        Ok(dictionary)
    }

    /// What the compiled dictionary `file` holds, read from its head and
    /// the count after its text, so a list can say it without loading the
    /// dictionary.
    ///
    /// # Errors
    ///
    /// [`Error::Compiled`] if `file` is not one, ends early, or will not
    /// read.
    pub fn summary_in(file: &mut (impl Read + Seek)) -> Result<Summary, Error> {
        let mut head = Vec::new();
        let unread = |_| compiled("it will not read");
        file.by_ref()
            .take(SUMMARY_HEAD)
            .read_to_end(&mut head)
            .map_err(unread)?;
        let mut reading = Compiled { bytes: &head };
        let (_, credit, _, length) = reading.preamble()?;
        let text_at = head.len() - reading.bytes.len();
        file.seek(SeekFrom::Start((text_at + length) as u64))
            .map_err(unread)?;
        let mut count = [0; 4];
        file.read_exact(&mut count)
            .map_err(|_| compiled("it ends early"))?;
        let entries = (Compiled { bytes: &count }.number()? as usize)
            .checked_sub(1)
            .filter(|&entries| entries > 0)
            .ok_or_else(|| compiled("its entry table is not the length it states"))?;
        Ok(Summary { credit, entries })
    }
}

/// How much of a compiled dictionary's start [`Dictionary::summary_in`]
/// reads: enough for any name and credit, and the text's length after them.
const SUMMARY_HEAD: u64 = 4 * 1024;

/// What a compiled dictionary says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// Whom it is credited to, where its format gave a credit.
    pub credit: Option<String>,
    /// How many entries it holds.
    pub entries: usize,
}

/// Writes `field` after its length.
fn write_field(bytes: &mut Vec<u8>, field: &[u8]) {
    bytes.extend_from_slice(&(field.len() as u32).to_le_bytes());
    bytes.extend_from_slice(field);
}

/// Whether `starts` addresses `text` as a run of whole records, each with
/// its two fields.
fn check_records(text: &str, starts: &[u32]) -> Result<(), Error> {
    if starts.first() != Some(&0) || starts.last().map(|&end| end as usize) != Some(text.len()) {
        return Err(compiled("its entries do not cover its text"));
    }
    for pair in starts.windows(2) {
        let (start, end) = (pair[0] as usize, pair[1] as usize);
        let record = (start < end)
            .then(|| text.get(start..end))
            .flatten()
            .ok_or_else(|| compiled("an entry lies outside its text"))?;
        if record.matches(FIELD).count() != 2 {
            return Err(compiled("an entry is not a record"));
        }
    }
    Ok(())
}

fn compiled(reason: &str) -> Error {
    Error::Compiled(format!("the compiled dictionary is unreadable: {reason}"))
}

/// A compiled dictionary being read from the front.
struct Compiled<'a> {
    bytes: &'a [u8],
}

impl<'a> Compiled<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        if self.bytes.len() < length {
            return Err(compiled("it ends early"));
        }
        let (taken, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        Ok(taken)
    }

    fn number(&mut self) -> Result<u32, Error> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// The name and credit a compiled dictionary starts with, after its
    /// magic and version, and that version; one before credits gives none.
    fn head(&mut self) -> Result<(String, Option<String>, u32), Error> {
        if self.take(MAGIC.len())? != MAGIC {
            return Err(compiled("it is not a compiled dictionary"));
        }
        let version = self.number()?;
        if ![VERSION, UNFLAGGED, UNCREDITED].contains(&version) {
            return Err(compiled(&format!(
                "it was compiled as version {version} and this reads {VERSION}; import it again"
            )));
        }
        let name = self.text()?;
        let credit = match version {
            UNCREDITED => None,
            _ => Some(self.text()?).filter(|credit| !credit.is_empty()),
        };
        Ok((name, credit, version))
    }

    /// The head, then the flags and the length of the text that follows
    /// them: everything before the text.
    fn preamble(&mut self) -> Result<(String, Option<String>, u8, usize), Error> {
        let (name, credit, version) = self.head()?;
        // A flag this does not know is one a later langdu set, and is left.
        let flags = match version {
            VERSION => self.take(1)?[0],
            _ => 0,
        };
        let length = self.number()? as usize;
        Ok((name, credit, flags, length))
    }

    fn text(&mut self) -> Result<String, Error> {
        let length = self.number()? as usize;
        let bytes = self.take(length)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| compiled("its text is not UTF-8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::index::{sample, senses};

    fn summary(bytes: &[u8]) -> Summary {
        Dictionary::summary_in(&mut std::io::Cursor::new(bytes)).expect("a summary")
    }

    #[test]
    fn a_compiled_dictionary_reads_back_as_the_same_dictionary() {
        let dictionary = sample();
        let read = Dictionary::from_compiled(dictionary.compiled()).expect("it reads back");
        assert_eq!(read.name(), "樣本");
        assert_eq!(read.entry_count(), dictionary.entry_count());
        for word in ["天氣", "干", "乾", "幹", "乾净", "沒有"] {
            assert_eq!(
                senses(&read.look_up(word)),
                senses(&dictionary.look_up(word))
            );
        }
    }

    /// The head and the count say what a full load does, and a file cut
    /// before its count is refused rather than miscounted.
    #[test]
    fn a_summary_says_what_a_full_load_does() {
        let mut dictionary = sample();
        dictionary.credit = Some("某出版社".to_owned());
        let bytes = dictionary.compiled();

        let summary = summary(&bytes);
        assert_eq!(summary.entries, dictionary.entry_count());
        assert_eq!(summary.credit.as_deref(), Some("某出版社"));

        let short = &bytes[..bytes.len() - dictionary.entry_count() * 4 - 6];
        assert!(matches!(
            Dictionary::summary_in(&mut std::io::Cursor::new(short)),
            Err(Error::Compiled(_))
        ));
    }

    #[test]
    fn a_compiled_dictionary_that_ends_early_is_refused() {
        let bytes = sample().compiled();
        for length in [0, 7, 12, bytes.len() - 1] {
            assert!(
                matches!(
                    Dictionary::from_compiled(bytes[..length].to_vec()),
                    Err(Error::Compiled(_))
                ),
                "{length}"
            );
        }
    }

    #[test]
    fn a_compiled_entry_outside_its_text_is_refused() {
        let mut bytes = sample().compiled();
        let last = bytes.len() - 4;
        bytes[last..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            Dictionary::from_compiled(bytes),
            Err(Error::Compiled(_))
        ));
    }

    #[test]
    fn a_compiled_entry_split_inside_a_character_is_refused() {
        let dictionary = sample();
        let mut bytes = dictionary.compiled();
        let second = bytes.len() - 4 * (dictionary.entry_count());
        bytes[second..second + 4].copy_from_slice(&1_u32.to_le_bytes());
        assert!(matches!(
            Dictionary::from_compiled(bytes),
            Err(Error::Compiled(_))
        ));
    }

    /// `bytes`, compiled with no credit, as the layout before flags wrote
    /// them: no flags byte after the empty credit, and version 2.
    fn unflagged(mut bytes: Vec<u8>) -> Vec<u8> {
        let name = u32::from_le_bytes(bytes[12..16].try_into().expect("four bytes")) as usize;
        bytes.remove(20 + name);
        bytes[8..12].copy_from_slice(&UNFLAGGED.to_le_bytes());
        bytes
    }

    /// The same, as the layout before credits wrote them: no credit field
    /// either, and version 1.
    fn uncredited(bytes: Vec<u8>) -> Vec<u8> {
        let mut bytes = unflagged(bytes);
        let name = u32::from_le_bytes(bytes[12..16].try_into().expect("four bytes")) as usize;
        bytes.drain(16 + name..20 + name);
        bytes[8..12].copy_from_slice(&UNCREDITED.to_le_bytes());
        bytes
    }

    /// A dictionary of one entry, its readings as written if `is_as_written`.
    fn one_entry(is_as_written: bool) -> Dictionary {
        let mut builder = crate::dictionary::Builder::new("樣本");
        if is_as_written {
            builder.as_written();
        }
        let mut body = crate::dictionary::Body::new();
        body.line(0);
        body.push(crate::dictionary::RunKind::Plain, "sense");
        builder.push(["字"], Some("bau24"), body).expect("it fits");
        builder.finish().expect("one entry").dictionary
    }

    #[test]
    fn readings_that_are_not_pinyin_are_said_so_and_read_back_so() {
        for is_as_written in [true, false] {
            let dictionary = one_entry(is_as_written);
            assert_eq!(dictionary.is_as_written(), is_as_written);
            let read = Dictionary::from_compiled(dictionary.compiled()).expect("it reads back");
            assert_eq!(read.is_as_written(), is_as_written);
            assert_eq!(read.look_up("字")[0].reading(), Some("bau24"));
        }
    }

    #[test]
    fn a_dictionary_compiled_before_flags_still_reads_with_none() {
        for older in [unflagged, uncredited] {
            let bytes = older(one_entry(true).compiled());
            let read = Dictionary::from_compiled(bytes).expect("it reads");
            assert!(!read.is_as_written());
            assert_eq!(read.look_up("字")[0].reading(), Some("bau24"));
        }
    }

    #[test]
    fn a_credit_is_kept_and_read_from_the_head_alone() {
        let mut builder = crate::dictionary::Builder::new("樣本");
        builder.credit("中華民國教育部");
        let mut body = crate::dictionary::Body::new();
        body.line(0);
        body.push(crate::dictionary::RunKind::Plain, "sense");
        builder.push(["字"], None, body).expect("it fits");
        let bytes = builder.finish().expect("one entry").dictionary.compiled();
        let credited = Some("中華民國教育部".to_owned());
        // Magic, version, then the name and the credit, each after its length.
        let head = 8 + 4 + (4 + "樣本".len()) + (4 + "中華民國教育部".len());
        assert_eq!(summary(&bytes).credit, credited);
        let cut = Dictionary::summary_in(&mut std::io::Cursor::new(&bytes[..head - 1]));
        assert!(cut.is_err());
        let read = Dictionary::from_compiled(bytes).expect("it reads back");
        assert_eq!(read.credit, credited);
        assert_eq!(summary(&sample().compiled()).credit, None);
    }

    #[test]
    fn a_dictionary_compiled_before_credits_still_reads() {
        let dictionary = sample();
        let bytes = uncredited(dictionary.compiled());
        assert_eq!(summary(&bytes).credit, None);
        let read = Dictionary::from_compiled(bytes).expect("it reads");
        assert_eq!(read.name(), "樣本");
        assert_eq!(
            senses(&read.look_up("天氣")),
            senses(&dictionary.look_up("天氣"))
        );
    }

    #[test]
    fn another_version_is_refused_with_a_way_out() {
        let mut bytes = sample().compiled();
        bytes[8..12].copy_from_slice(&(VERSION + 1).to_le_bytes());
        let Err(Error::Compiled(reason)) = Dictionary::from_compiled(bytes) else {
            panic!("expected a refusal");
        };
        assert!(reason.contains("import it again"), "{reason}");
    }
}

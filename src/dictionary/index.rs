//! A dictionary: every entry's record in one text, and an index of its
//! headwords folded into one script.

use crate::dictionary::entry::{Body, EntryRef, FIELD, HEADWORD, cleaned};
use crate::dictionary::error::Error;
use crate::dictionary::fold::{fold, fold_char};
use crate::dictionary::import::Imported;

/// One dictionary, every entry's text held in a single buffer.
///
/// A map of headwords to owned entries spends several allocations an entry,
/// which for a dictionary of 400,000 entries is most of its memory. Here an
/// entry is a record in `text` and an offset, and the index is spans.
#[derive(Debug)]
pub struct Dictionary {
    name: String,
    /// Whom the dictionary is credited to, as its licence asks, where its
    /// format says.
    pub(super) credit: Option<String>,
    /// Whether its readings are shown as they are written, being in
    /// something other than pinyin.
    pub(super) is_as_written: bool,
    pub(super) text: String,
    /// Where each record starts in `text`, and where the last one ends.
    pub(super) starts: Vec<u32>,
    /// Every headword folded, back to back.
    folded: String,
    /// Each headword's folded span and its entry, sorted by the folded
    /// headword and then by entry, so a lookup answers in file order.
    index: Vec<Key>,
}

#[derive(Debug, Clone, Copy)]
struct Key {
    start: u32,
    end: u32,
    entry: u32,
}

impl Dictionary {
    /// What the dictionary is called.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether its readings are in something other than pinyin, such as
    /// Tâi-lô, and so are shown as written: never given tone marks from a
    /// trailing digit, and never a Mandarin tone's colour.
    #[must_use]
    pub const fn is_as_written(&self) -> bool {
        self.is_as_written
    }

    /// Credits it to `credit`, unless its source credited it already.
    pub fn credit_unless_given(&mut self, credit: &str) {
        if self.credit.is_none() {
            self.credit = tidied(credit);
        }
    }

    /// Calls it `name`, which is how a list that names it by its own row
    /// keeps that name on the card.
    pub fn rename(&mut self, name: &str) {
        self.name = crate::dictionary::entry::cleaned(name);
    }

    /// How many entries it holds. Never zero: a file that yields none is
    /// refused rather than loaded.
    #[must_use]
    pub const fn entry_count(&self) -> usize {
        self.starts.len() - 1
    }

    /// The entries for `word`, in either script, in file order.
    ///
    /// The word and every headword are folded before they are compared, so
    /// a Traditional word finds a Simplified headword. An entry whose own
    /// headword is the word is an exact match; only where there is none do
    /// the entries that merely fold to it answer, which is how a Traditional
    /// 乾 reaches 干 in a dictionary that holds no 乾.
    #[must_use]
    pub fn look_up(&self, word: &str) -> Vec<EntryRef<'_>> {
        let key = fold(word);
        let first = self
            .index
            .partition_point(|&at| self.key(at) < key.as_str());
        let mut matched: Vec<EntryRef<'_>> = Vec::new();
        let mut previous = None;
        for &at in self.index[first..]
            .iter()
            .take_while(|&&at| self.key(at) == key)
        {
            if previous.replace(at.entry) != Some(at.entry) {
                matched.push(self.entry(at.entry as usize));
            }
        }
        let is_exact = |entry: &EntryRef<'_>| entry.headwords().any(|headword| headword == word);
        if matched.iter().any(is_exact) {
            matched.retain(is_exact);
        }
        matched
    }

    /// Every distinct headword, folded, in order. This is the lexicon the
    /// segmenter is built from, so every word it finds is one some
    /// dictionary can answer for.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        let mut previous: Option<&str> = None;
        self.index.iter().filter_map(move |&at| {
            let key = self.key(at);
            (previous.replace(key) != Some(key)).then_some(key)
        })
    }

    /// Every entry, in the order they were pushed.
    #[cfg(test)]
    pub fn entries(&self) -> impl Iterator<Item = EntryRef<'_>> {
        (0..self.entry_count()).map(|at| self.entry(at))
    }

    fn key(&self, at: Key) -> &str {
        &self.folded[at.start as usize..at.end as usize]
    }

    fn entry(&self, entry: usize) -> EntryRef<'_> {
        let start = self.starts[entry] as usize;
        let end = self.starts[entry + 1] as usize;
        EntryRef::new(&self.text[start..end])
    }

    /// A dictionary made of `text` and `starts`, which describe themselves:
    /// the index is rebuilt from the headwords rather than trusted.
    pub(super) fn indexed(name: String, mut text: String, starts: Vec<u32>) -> Result<Self, Error> {
        text.shrink_to_fit();
        let mut folded = String::new();
        let mut index = Vec::with_capacity(starts.len());
        for entry in 0..starts.len() - 1 {
            let record = &text[starts[entry] as usize..starts[entry + 1] as usize];
            let first = index.len();
            for headword in EntryRef::new(record).headwords() {
                let start = offset(folded.len())?;
                folded.extend(headword.chars().map(fold_char));
                let key = Key {
                    start,
                    end: offset(folded.len())?,
                    entry: entry as u32,
                };
                // A Traditional headword and its Simplified one mostly fold
                // to one key, which the entry needs once.
                let is_repeat = index[first..].iter().any(|&held: &Key| {
                    folded[held.start as usize..held.end as usize]
                        == folded[key.start as usize..key.end as usize]
                });
                if is_repeat {
                    folded.truncate(start as usize);
                } else {
                    index.push(key);
                }
            }
        }
        folded.shrink_to_fit();
        index.shrink_to_fit();
        index.sort_unstable_by(|&left, &right| {
            folded[left.start as usize..left.end as usize]
                .cmp(&folded[right.start as usize..right.end as usize])
                .then(left.entry.cmp(&right.entry))
        });
        Ok(Self {
            name,
            credit: None,
            is_as_written: false,
            text,
            starts,
            folded,
            index,
        })
    }
}

/// `credit` as a dictionary keeps it: cleaned and trimmed, and none if
/// nothing is left.
fn tidied(credit: &str) -> Option<String> {
    Some(cleaned(credit).trim().to_owned()).filter(|credit| !credit.is_empty())
}

/// A position in a dictionary's text, which a record is addressed by.
fn offset(at: usize) -> Result<u32, Error> {
    u32::try_from(at)
        .map_err(|_| Error::Unreadable("the dictionary is larger than 4GB of text".to_owned()))
}

/// A dictionary being written, an entry at a time.
#[derive(Debug)]
pub struct Builder {
    name: String,
    credit: Option<String>,
    is_as_written: bool,
    text: String,
    starts: Vec<u32>,
    skipped: usize,
}

impl Builder {
    /// An empty dictionary called `name`.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: cleaned(name).trim().to_owned(),
            credit: None,
            is_as_written: false,
            text: String::new(),
            starts: vec![0],
            skipped: 0,
        }
    }

    /// Adds an entry. Headwords that are empty once cleaned are dropped, and
    /// an entry left with none, or with no body, is skipped and counted,
    /// since a ragged entry should not cost a reader the rest.
    ///
    /// # Errors
    ///
    /// If the dictionary would pass 4GB of text.
    pub fn push<'h>(
        &mut self,
        headwords: impl IntoIterator<Item = &'h str>,
        reading: Option<&str>,
        body: Body,
    ) -> Result<(), Error> {
        let mut kept: Vec<String> = Vec::new();
        for headword in headwords {
            let headword = cleaned(headword).trim().to_owned();
            if !headword.is_empty() && !kept.contains(&headword) {
                kept.push(headword);
            }
        }
        let body = body.into_text();
        if kept.is_empty() || body.is_empty() {
            self.skipped += 1;
            return Ok(());
        }
        for (at, headword) in kept.iter().enumerate() {
            if at > 0 {
                self.text.push(HEADWORD);
            }
            self.text.push_str(headword);
        }
        self.text.push(FIELD);
        if let Some(reading) = reading {
            self.text.push_str(cleaned(reading).trim());
        }
        self.text.push(FIELD);
        self.text.push_str(&body);
        self.starts.push(offset(self.text.len())?);
        Ok(())
    }

    /// Credits the dictionary to `credit`, which its compiled form keeps.
    pub fn credit(&mut self, credit: &str) {
        self.credit = tidied(credit);
    }

    /// Says its readings are not pinyin, which its compiled form keeps: see
    /// [`Dictionary::is_as_written`].
    pub const fn as_written(&mut self) {
        self.is_as_written = true;
    }

    /// The dictionary, indexed, and how many entries it skipped.
    ///
    /// # Errors
    ///
    /// [`Error::Empty`] if no entry was kept.
    pub fn finish(self) -> Result<Imported, Error> {
        if self.starts.len() < 2 {
            return Err(Error::Empty(format!(
                "{} held no entry with a headword and a body",
                self.name
            )));
        }
        let mut dictionary = Dictionary::indexed(self.name, self.text, self.starts)?;
        dictionary.credit = self.credit;
        dictionary.is_as_written = self.is_as_written;
        Ok(Imported {
            dictionary,
            skipped: self.skipped,
        })
    }
}

/// The fixtures the compiled form's tests read back.
#[cfg(test)]
pub(super) use tests::{sample, senses};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::entry::RunKind;

    fn plain(text: &str) -> Body {
        let mut body = Body::new();
        body.push(RunKind::Plain, text);
        body
    }

    pub(crate) fn sample() -> Dictionary {
        let mut builder = Builder::new("樣本");
        for (headwords, sense) in [
            (["天氣", "天气"], "weather"),
            (["乾淨", "干净"], "clean"),
            (["干", "干"], "shield"),
            (["幹", "干"], "trunk"),
        ] {
            builder
                .push(headwords, None, plain(sense))
                .expect("it fits");
        }
        builder.finish().expect("it holds entries").dictionary
    }

    pub(crate) fn senses(entries: &[EntryRef<'_>]) -> Vec<String> {
        entries
            .iter()
            .flat_map(|entry| entry.lines().map(|line| line.text()))
            .collect()
    }

    #[test]
    fn a_word_is_found_in_either_script() {
        let dictionary = sample();
        assert_eq!(senses(&dictionary.look_up("天氣")), ["weather"]);
        assert_eq!(senses(&dictionary.look_up("天气")), ["weather"]);
    }

    #[test]
    fn a_word_spelled_in_neither_finds_what_it_folds_to() {
        assert_eq!(senses(&sample().look_up("乾净")), ["clean"]);
    }

    #[test]
    fn exact_headwords_answer_before_those_that_only_fold_to_the_word() {
        let dictionary = sample();
        assert_eq!(senses(&dictionary.look_up("幹")), ["trunk"]);
        assert_eq!(senses(&dictionary.look_up("干")), ["shield", "trunk"]);
        assert_eq!(senses(&dictionary.look_up("乾")), ["shield", "trunk"]);
    }

    #[test]
    fn the_keys_are_folded_and_distinct() {
        let dictionary = sample();
        assert_eq!(
            dictionary.keys().collect::<Vec<_>>(),
            ["天气", "干", "干净"]
        );
    }

    #[test]
    fn an_entry_with_no_headword_or_no_body_is_skipped() {
        let mut builder = Builder::new("樣本");
        builder
            .push([" ", "\u{7}"], None, plain("x"))
            .expect("it fits");
        builder.push(["字"], None, Body::new()).expect("it fits");
        builder.push(["白"], None, plain(" \n ")).expect("it fits");
        builder.push(["好"], None, plain("good")).expect("it fits");
        let imported = builder.finish().expect("one entry is kept");
        assert_eq!(imported.skipped, 3);
        assert_eq!(imported.dictionary.entry_count(), 1);

        let mut empty = Builder::new("空");
        empty.push(["字"], None, Body::new()).expect("it fits");
        assert!(matches!(empty.finish(), Err(Error::Empty(_))));
    }
}

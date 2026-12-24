//! The voice's symbols: zhuyin, `ARPAbet`, the marks it pauses at, and the
//! row each has in the encoder's table.

use std::collections::HashMap;

use serde::Deserialize;

use crate::tts::Error;

/// The languages a symbol is said in, as the encoder numbers them.
pub(super) const CHINESE: u32 = 0;
pub(super) const ENGLISH: u32 = 1;

/// The tone of a symbol that has none: a mark, a pause, an unstressed
/// vowel.
const TONELESS: u32 = 0;

/// The highest tone the voice has, the neutral one.
const NEUTRAL: u32 = 5;

/// The pause between words.
const PAUSE: &str = "SP";

/// Initials that are a syllable by themselves, and the vowel such a
/// syllable is given so that it has a rime to be said on.
const EMPTY_RIMED: &str = "ㄓㄔㄕㄖㄗㄘㄙ";
const SYLLABIC: char = 'ㄭ';

/// Where an utterance too long to say at once is cut, the best place
/// first: after the end of a sentence, else of a clause.
const BREAKS: [&str; 2] = [".!?…", ","];

/// A `symbol_table.json`. Its list is read rather than the map beside it:
/// as published the map lacks the last symbol the voice was trained with.
#[derive(Deserialize)]
struct SymbolTable {
    /// Every symbol, at the row the encoder has for it.
    symbols: Vec<String>,
}

/// One symbol as the encoder takes it, and the word it is said for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Phone {
    pub(super) id: u32,
    pub(super) tone: u32,
    pub(super) language: u32,
    pub(super) word: usize,
}

#[derive(Debug)]
pub(super) struct Symbols {
    ids: HashMap<String, u32>,
    pause: u32,
}

impl Symbols {
    /// Reads a `symbol_table.json`.
    pub(super) fn read(table: &[u8]) -> Result<Self, Error> {
        let table: SymbolTable = serde_json::from_slice(table)
            .map_err(|why| Error::Tokenizer(format!("the symbol table: {why}")))?;
        let ids: HashMap<String, u32> = table.symbols.into_iter().zip(0..).collect();
        let pause = *ids
            .get(PAUSE)
            .ok_or_else(|| Error::Tokenizer(format!("a symbol table without {PAUSE}")))?;
        Ok(Self { ids, pause })
    }

    pub(super) fn id_of(&self, symbol: char) -> Option<u32> {
        self.ids.get(symbol.encode_utf8(&mut [0; 4])).copied()
    }

    /// The rows of the marks an utterance is cut after, the best first.
    pub(super) fn breaks(&self) -> Vec<Vec<u32>> {
        BREAKS
            .iter()
            .map(|marks| marks.chars().filter_map(|mark| self.id_of(mark)).collect())
            .collect()
    }

    /// A syllable's zhuyin in `tone`, for `word`.
    pub(super) fn syllable(&self, phones: &mut Vec<Phone>, zhuyin: &str, tone: u32, word: usize) {
        let mut initials = zhuyin.chars();
        let is_empty_rimed = initials
            .next()
            .is_some_and(|initial| EMPTY_RIMED.contains(initial))
            && initials.next().is_none();
        let said = zhuyin.chars().chain(is_empty_rimed.then_some(SYLLABIC));
        phones.extend(said.filter_map(|symbol| {
            Some(Phone {
                id: self.id_of(symbol)?,
                tone: tone.min(NEUTRAL),
                language: CHINESE,
                word,
            })
        }));
    }

    /// An English word's phonemes, each vowel's stress its tone, and the
    /// pause after the word.
    pub(super) fn english(&self, phones: &mut Vec<Phone>, phonemes: &[&str], word: usize) {
        for phoneme in phonemes {
            let bare = phoneme.trim_end_matches(|stress: char| stress.is_ascii_digit());
            let stress = phoneme[bare.len()..].parse().unwrap_or(TONELESS);
            if let Some(&id) = self.ids.get(bare) {
                phones.push(Phone {
                    id,
                    tone: stress,
                    language: ENGLISH,
                    word,
                });
            }
        }
        self.pause(phones, ENGLISH, word);
    }

    /// A mark, by the symbol the voice has for it.
    pub(super) fn mark(phones: &mut Vec<Phone>, id: u32, word: usize) {
        phones.push(Phone {
            id,
            tone: TONELESS,
            language: CHINESE,
            word,
        });
    }

    /// A space, which is a pause unless one was just made or nothing has
    /// been said yet.
    pub(super) fn space(&self, phones: &mut Vec<Phone>, word: usize) {
        if phones.last().is_some_and(|last| last.id != self.pause) {
            self.pause(phones, CHINESE, word);
        }
    }

    fn pause(&self, phones: &mut Vec<Phone>, language: u32, word: usize) {
        phones.push(Phone {
            id: self.pause,
            tone: TONELESS,
            language,
            word,
        });
    }
}

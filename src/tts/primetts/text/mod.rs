//! What a sentence goes through before `PrimeTTS` can say it: its numbers
//! written as they are said, a per cent sign read before its number, its
//! digits written out by the rules, its characters read by the lexicon over
//! the words it was given in, its English looked up, and all of it spelled
//! in the voice's symbols with the word each symbol is said for.

mod english;
mod lexicon;
mod readings;
mod symbols;
#[cfg(test)]
mod tests;
mod tones;

pub(super) use self::readings::VERSION as READINGS;

use self::english::English;
use self::lexicon::Lexicon;
use self::symbols::Symbols;
use self::tones::{Syllable, Within, settle};
use super::PrimeTtsFiles;
use crate::tts::Error;
use crate::tts::text::{Rules, Script, composed, spell_out, word_at, word_ends};

/// Punctuation the voice has no symbol for, and the mark it pauses at
/// instead. A bracket is a comma: an aside is set off by a pause.
const FOLDED: [(char, char); 22] = [
    ('，', ','),
    ('、', ','),
    ('；', ','),
    (';', ','),
    ('：', ','),
    (':', ','),
    ('—', ','),
    ('。', '.'),
    ('．', '.'),
    ('？', '?'),
    ('！', '!'),
    ('⋯', '…'),
    ('（', ','),
    ('）', ','),
    ('(', ','),
    (')', ','),
    ('［', ','),
    ('］', ','),
    ('[', ','),
    (']', ','),
    ('【', ','),
    ('】', ','),
];

/// The mark a quotation is opened and closed with in English, which is a
/// symbol of the voice's only as part of a word.
const APOSTROPHE: char = '\'';

/// A sentence as the voice says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spelling {
    /// Each symbol's row in the symbol table.
    pub ids: Vec<u32>,
    /// Each symbol's tone, or an English vowel's stress.
    pub tones: Vec<u32>,
    /// Each symbol's language.
    pub languages: Vec<u32>,
    /// For each word, how many of the symbols have been said by its end.
    pub ends: Vec<usize>,
    /// Letters and characters nothing was said for: the lexicon and the
    /// dictionary hold no reading of them.
    pub unread: String,
    /// Whether anything but pauses is said.
    pub is_voiced: bool,
}

/// One character of a sentence as the rules wrote it, where it starts, the
/// word it was written for, and how many per cent signs' readings end
/// before it.
#[derive(Debug, Clone, Copy)]
struct Placed {
    character: char,
    at: usize,
    word: usize,
    apart: usize,
}

/// What is said for a stretch of the sentence.
#[derive(Debug)]
enum Sound<'a> {
    Syllable(Syllable<'a>),
    /// A word's phonemes, each vowel with its stress.
    English(Vec<&'a str>),
    /// A mark, by the voice's symbol for it.
    Mark(u32),
    Space,
}

#[derive(Debug)]
pub(super) struct Text {
    symbols: Symbols,
    lexicon: Lexicon,
    english: English,
    rules: Rules,
}

impl Text {
    pub(super) fn read(files: &PrimeTtsFiles<'_>) -> Result<Self, Error> {
        Ok(Self {
            symbols: Symbols::read(files.symbols)?,
            lexicon: Lexicon::read(files.lexicon)?,
            english: English::read(files.english)?,
            rules: Rules::read(files.rules)?,
        })
    }

    /// The rows of the marks an utterance is cut after, the best first.
    pub(super) fn breaks(&self) -> Vec<Vec<u32>> {
        self.symbols.breaks()
    }

    /// `words`, which are a sentence in order and whole, as the voice says
    /// them.
    pub(super) fn spell(&self, words: &[&str]) -> Spelling {
        let (text, placed) = self.written(words);
        let mut spelling = Spelling::default();
        let mut sounds = self.sounds(&text, &placed, &mut spelling.unread);
        settle(&mut sounds);
        let mut phones = Vec::new();
        for (word, sound) in &sounds {
            match sound {
                Sound::Syllable(syllable) => {
                    self.symbols
                        .syllable(&mut phones, syllable.zhuyin, syllable.tone, *word);
                }
                Sound::English(phonemes) => self.symbols.english(&mut phones, phonemes, *word),
                Sound::Mark(id) => Symbols::mark(&mut phones, *id, *word),
                Sound::Space => self.symbols.space(&mut phones, *word),
            }
        }
        spelling.is_voiced = sounds
            .iter()
            .any(|(_, sound)| matches!(sound, Sound::Syllable(_) | Sound::English(_)));
        spelling.ends = (0..words.len())
            .map(|word| phones.partition_point(|phone| phone.word <= word))
            .collect();
        for phone in phones {
            spelling.ids.push(phone.id);
            spelling.tones.push(phone.tone);
            spelling.languages.push(phone.language);
        }
        spelling
    }

    /// The sentence with its signs and digits written out, and each
    /// character of it with the word it was written while reading.
    fn written(&self, words: &[&str]) -> (String, Vec<Placed>) {
        let ends = word_ends(words);
        let spelled = spell_out(&words.concat(), Script::Traditional);
        let (text, read_of_spelled) = self.rules.rewrite_aligned(&spelled.text);
        let read = composed(&read_of_spelled, &spelled.read);
        let placed = text
            .char_indices()
            .map(|(at, character)| Placed {
                character,
                at,
                word: word_at(&ends, read[at]),
                apart: spelled
                    .inserted
                    .partition_point(|&end| end < read_of_spelled[at]),
            })
            .collect();
        (text, placed)
    }

    /// What is said for each stretch of `text`, with the word it is said
    /// for. What nothing is said for is added to `unread`.
    fn sounds<'a>(
        &'a self,
        text: &str,
        placed: &[Placed],
        unread: &mut String,
    ) -> Vec<(usize, Sound<'a>)> {
        let mut sounds = Vec::new();
        let mut at = 0;
        while let Some(&Placed {
            character, word, ..
        }) = placed.get(at)
        {
            let rest = &placed[at..];
            let mut taken = 1;
            if character.is_ascii_alphabetic() {
                taken = rest
                    .iter()
                    .take_while(|next| is_of_a_word(next.character))
                    .count();
                let spelled = stretch(text, rest, taken);
                let phonemes = self.english.said(spelled);
                if phonemes.is_empty() {
                    unread.push_str(spelled);
                } else {
                    sounds.push((word, Sound::English(phonemes)));
                }
            } else if character.is_whitespace() {
                sounds.push((word, Sound::Space));
            } else if let Some(id) = self.mark(character) {
                sounds.push((word, Sound::Mark(id)));
            } else if let Some(phrase) = self.phrase(text, rest) {
                taken = phrase.len();
                let read = rest.iter().zip(phrase).enumerate();
                sounds.extend(read.map(|(within, (placed, reading))| {
                    let within = Within {
                        is_first: within == 0,
                        is_last: within + 1 == phrase.len(),
                    };
                    let said = Syllable::of(placed.character, reading, within);
                    (placed.word, Sound::Syllable(said))
                }));
            } else if let Some(reading) = self.lexicon.character(character) {
                let said = Syllable::of(character, reading, Within::ALONE);
                sounds.push((word, Sound::Syllable(said)));
            } else if character.is_alphanumeric() {
                unread.push(character);
            }
            at += taken;
        }
        sounds
    }

    /// The symbol of the mark the voice pauses at for `character`, if it
    /// is punctuation it pauses at.
    fn mark(&self, character: char) -> Option<u32> {
        let folded = FOLDED
            .iter()
            .find(|(from, _)| *from == character)
            .map_or(character, |(_, mark)| *mark);
        (folded != APOSTROPHE).then(|| self.symbols.id_of(folded))?
    }

    /// The longest phrase the lexicon holds that starts `rest` and ends
    /// where one of the sentence's words does, or lies whole inside one, as
    /// 地緣 in 地緣政治: a phrase that starts in one word and ends inside
    /// another is two words' characters read as one that is not there. What a
    /// per cent sign is read as is a word of its own here, as it is said
    /// apart from its number.
    fn phrase(&self, text: &str, rest: &[Placed]) -> Option<&[String]> {
        let longest = self.lexicon.longest().min(rest.len());
        (2..=longest)
            .rev()
            .filter(|&length| {
                let last = rest[length - 1];
                let is_within = last.word == rest[0].word;
                let ends_a_word = rest
                    .get(length)
                    .is_none_or(|next| (next.word, next.apart) != (last.word, last.apart));
                last.apart == rest[0].apart && (is_within || ends_a_word)
            })
            .find_map(|length| self.lexicon.phrase(stretch(text, rest, length)))
    }
}

/// Whether `character` is part of an English word: a letter, or the
/// apostrophe of a contraction.
const fn is_of_a_word(character: char) -> bool {
    character.is_ascii_alphabetic() || character == APOSTROPHE
}

/// The first `length` characters of `rest`, as they are written in `text`.
fn stretch<'a>(text: &'a str, rest: &[Placed], length: usize) -> &'a str {
    let end = rest.get(length).map_or(text.len(), |next| next.at);
    &text[rest[0].at..end]
}

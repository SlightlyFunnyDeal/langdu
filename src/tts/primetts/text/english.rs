//! English as the voice says it: a pronouncing dictionary of `ARPAbet`, and
//! a word it lacks spelled out a letter at a time.

use std::collections::HashMap;

use super::APOSTROPHE;
use crate::tts::Error;

/// What a line's comment starts with, and what marks a word's second and
/// later pronunciations, which are passed over for its first.
const COMMENT: char = '#';
const VARIANT: char = '(';

/// What follows a letter in the entry that names it: `b.` is said "bee".
const LETTER: char = '.';

/// The longest word in capitals read letter by letter, as `AI` and `USA`
/// are; a longer one is read as a word where the dictionary holds it.
const SPELLED_OUT: usize = 3;

#[derive(Debug)]
pub(super) struct English {
    /// A word, lowercased, to its phonemes, a space between each.
    words: HashMap<String, Box<str>>,
}

impl English {
    /// Reads a `cmudict.dict`: `word phoneme phoneme ...` a line.
    pub(super) fn read(dictionary: &[u8]) -> Result<Self, Error> {
        let dictionary = str::from_utf8(dictionary)
            .map_err(|why| Error::Tokenizer(format!("the English dictionary: {why}")))?;
        let words = dictionary
            .lines()
            .filter_map(|line| {
                let entry = line.split(COMMENT).next().unwrap_or(line).trim();
                let (word, phonemes) = entry.split_once(' ')?;
                (!word.contains(VARIANT)).then(|| (word.to_owned(), phonemes.trim().into()))
            })
            .collect();
        Ok(Self { words })
    }

    /// The phonemes `word` is said in, each vowel with its stress: the
    /// dictionary's for a word it holds, and otherwise each letter's name.
    /// Empty where it holds neither. A quoted word is taken out of its quotes.
    pub(super) fn said(&self, word: &str) -> Vec<&str> {
        let whole = self
            .whole(word)
            .or_else(|| self.whole(word.trim_matches(APOSTROPHE)));
        if let Some(phonemes) = whole {
            return phonemes.split(' ').collect();
        }
        word.to_ascii_lowercase()
            .chars()
            .filter(char::is_ascii_alphabetic)
            .filter_map(|letter| self.words.get(&format!("{letter}{LETTER}")))
            .flat_map(|phonemes| phonemes.split(' '))
            .collect()
    }

    /// The dictionary's entry for `word`, unless it is initials.
    fn whole(&self, word: &str) -> Option<&str> {
        let is_initials =
            word.len() <= SPELLED_OUT && word.bytes().all(|letter| letter.is_ascii_uppercase());
        self.words
            .get(&word.to_ascii_lowercase())
            .filter(|_| !is_initials)
            .map(AsRef::as_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DICTIONARY: &str = "a AH0\na. EY1\nai AY1\ni. AY1\nk. K EY1\no. OW1\n\
        read R EH1 D\nread(2) R IY1 D\naalen AE1 L AH0 N # place, german\nko K OW1\nko' K EY1 OW1 EH2\n";

    fn english() -> English {
        English::read(DICTIONARY.as_bytes()).expect("a dictionary")
    }

    #[test]
    fn a_word_is_said_as_its_first_entry_whatever_its_case() {
        assert_eq!(english().said("Read"), ["R", "EH1", "D"]);
        assert_eq!(english().said("aalen"), ["AE1", "L", "AH0", "N"]);
    }

    #[test]
    fn a_word_the_dictionary_lacks_is_spelled_out() {
        assert_eq!(english().said("oak"), ["OW1", "EY1", "K", "EY1"]);
    }

    #[test]
    fn a_short_word_in_capitals_is_spelled_out_though_the_dictionary_holds_it() {
        assert_eq!(english().said("AI"), ["EY1", "AY1"]);
        assert_eq!(english().said("ai"), ["AY1"]);
    }

    #[test]
    fn a_quoted_word_is_said_out_of_its_quotes_and_initials_are_still_spelled_out() {
        assert_eq!(english().said("read'"), ["R", "EH1", "D"]);
        assert_eq!(english().said("AI'"), ["EY1", "AY1"]);
        assert_eq!(english().said("ko'"), ["K", "EY1", "OW1", "EH2"]);
    }

    #[test]
    fn a_word_no_letter_of_which_has_a_name_is_not_said() {
        assert_eq!(english().said("zzz"), [] as [&str; 0]);
    }
}

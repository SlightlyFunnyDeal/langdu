//! The readings a sentence is said in: Taiwan Mandarin in zhuyin, a
//! character at a time or a phrase at a time where the phrase is read
//! otherwise than its characters.

use std::collections::HashMap;

use serde::Deserialize;

use super::readings::{CHARACTERS, PHRASES, VARIANTS};
use crate::tts::Error;

/// A `lexicon.json`: each reading a syllable in zhuyin and its tone as a
/// digit, a phrase's one for each of its characters.
#[derive(Debug, Deserialize)]
pub(super) struct Lexicon {
    characters: HashMap<char, String>,
    phrases: HashMap<String, Vec<String>>,
    /// Characters in the longest phrase.
    #[serde(skip)]
    longest: usize,
}

impl Lexicon {
    /// Reads a lexicon and corrects it with the readings this voice is
    /// known to want.
    pub(super) fn read(lexicon: &[u8]) -> Result<Self, Error> {
        let mut lexicon: Self = serde_json::from_slice(lexicon)
            .map_err(|why| Error::Tokenizer(format!("the lexicon: {why}")))?;
        lexicon
            .phrases
            .retain(|phrase, readings| phrase.chars().count() == readings.len());
        lexicon.correct(CHARACTERS, PHRASES, VARIANTS);
        lexicon.longest = lexicon
            .phrases
            .keys()
            .map(|phrase| phrase.chars().count())
            .max()
            .unwrap_or(0);
        Ok(lexicon)
    }

    #[expect(
        clippy::iter_over_hash_type,
        reason = "each entry is corrected on its own, so no order changes the result"
    )]
    fn correct(
        &mut self,
        characters: &[(char, &str)],
        phrases: &[(&str, &str)],
        variants: &[(char, &str, &str)],
    ) {
        for (phrase, held) in &mut self.phrases {
            for &(corrected, syllables) in phrases {
                for (found, _) in phrase.match_indices(corrected) {
                    let first = phrase[..found].chars().count();
                    let within = held[first..].iter_mut().zip(syllables.split(' '));
                    within.for_each(|(reading, syllable)| syllable.clone_into(reading));
                }
            }
            for (character, reading) in phrase.chars().zip(held) {
                revise(character, reading, variants);
            }
        }
        for (&character, reading) in &mut self.characters {
            revise(character, reading, variants);
        }
        for &(character, reading) in characters {
            self.characters.insert(character, reading.to_owned());
        }
        for &(phrase, syllables) in phrases {
            let syllables = syllables.split(' ').map(str::to_owned).collect();
            self.phrases.insert(phrase.to_owned(), syllables);
        }
    }

    /// Characters in the longest phrase held.
    pub(super) const fn longest(&self) -> usize {
        self.longest
    }

    /// A phrase's reading, a syllable for each of its characters.
    pub(super) fn phrase(&self, phrase: &str) -> Option<&[String]> {
        self.phrases.get(phrase).map(Vec::as_slice)
    }

    /// What a character is read as alone.
    pub(super) fn character(&self, character: char) -> Option<&str> {
        self.characters.get(&character).map(String::as_str)
    }
}

/// `reading` of `character` as the voice was trained to say it, where the
/// lexicon gives it a variant.
fn revise(character: char, reading: &mut String, variants: &[(char, &str, &str)]) {
    let trained = variants
        .iter()
        .find(|(varied, variant, _)| *varied == character && variant == reading);
    if let Some((_, _, trained)) = trained {
        (*trained).clone_into(reading);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEXICON: &str = r#"{
        "about": "a lexicon",
        "characters": {"亞": "ㄧㄚ3", "與": "ㄩ3", "呢": "ㄋㄜ1"},
        "phrases": {
            "參與": ["ㄘㄢ1", "ㄩ3"],
            "不參與者": ["ㄅㄨ4", "ㄘㄢ1", "ㄩ3", "ㄓㄜ3"],
            "亞洲": ["ㄧㄚ3", "ㄓㄡ1"],
            "少一個": ["ㄕㄠ3"]
        }
    }"#;

    fn corrected() -> Lexicon {
        let mut lexicon: Lexicon = serde_json::from_str(LEXICON).expect("a lexicon");
        lexicon.correct(
            &[('呢', "ㄋㄜ5")],
            &[("參與", "ㄘㄢ1 ㄩ4"), ("當作", "ㄉㄤ4 ㄗㄨㄛ4")],
            &[('亞', "ㄧㄚ3", "ㄧㄚ4")],
        );
        lexicon
    }

    #[test]
    fn a_corrected_phrase_is_corrected_inside_every_longer_one() {
        let lexicon = corrected();

        assert_eq!(
            lexicon.phrase("參與"),
            Some(&["ㄘㄢ1".to_owned(), "ㄩ4".to_owned()][..])
        );
        assert_eq!(lexicon.phrase("不參與者").expect("held")[2], "ㄩ4");
        assert_eq!(lexicon.character('與'), Some("ㄩ3"));
    }

    #[test]
    fn a_correction_the_lexicon_lacks_is_added_to_it() {
        let lexicon = corrected();

        assert_eq!(lexicon.phrase("當作").expect("added").len(), 2);
        assert_eq!(lexicon.character('呢'), Some("ㄋㄜ5"));
    }

    #[test]
    fn a_variant_reading_is_replaced_alone_and_in_a_phrase() {
        let lexicon = corrected();

        assert_eq!(lexicon.character('亞'), Some("ㄧㄚ4"));
        assert_eq!(lexicon.phrase("亞洲").expect("held")[0], "ㄧㄚ4");
    }

    #[test]
    fn a_phrase_without_a_reading_for_each_character_is_not_kept() {
        let lexicon = Lexicon::read(LEXICON.as_bytes()).expect("a lexicon");

        assert_eq!(lexicon.phrase("少一個"), None);
        assert_eq!(lexicon.longest(), 4);
        assert!(Lexicon::read(b"[]").is_err());
    }
}

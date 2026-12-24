//! What a sentence goes through before Kokoro can say it: its numbers
//! written as they are said, a per cent sign read before its number, its
//! digits written out by the voice's rules, its punctuation folded to the
//! marks the voice has symbols for, and its words looked up in the
//! lexicons, each phoneme kept with the word of the sentence it is said
//! for.

mod lexicon;

use std::collections::HashMap;

use self::lexicon::{Lexicon, Placed, is_word};
use crate::tts::Error;
use crate::tts::text::{Rules, Script, composed, spell_out, word_at, word_ends};

/// The marks the voice has symbols for.
const MARKS: &str = ",.;:!?";

/// Punctuation the voice has no symbol for, and the marks it is read as. A
/// bracket or a slash is a comma: its lexicons read a word with one against
/// it as no word, so an aside of Latin letters, "（National Post）", would go
/// unread.
const PUNCTUATION: [(char, &str); 19] = [
    ('，', ","),
    ('、', ","),
    ('：', ","),
    (':', ","),
    ('；', ";"),
    ('。', "."),
    ('？', "?"),
    ('！', "!"),
    ('…', "..."),
    ('（', ","),
    ('）', ","),
    ('(', ","),
    (')', ","),
    ('［', ","),
    ('］', ","),
    ('[', ","),
    (']', ","),
    ('／', ","),
    ('/', ","),
];

/// What the lexicons spell words with besides letters and digits.
const SPELLED_WITH: &str = "-'";

/// Where a run of phonemes too long to say at once is cut, the best place
/// first: after the end of a sentence, else of a clause, else of a phrase.
const BREAKS: [&str; 3] = [".!?", ";", ","];

fn is_mark(character: char) -> bool {
    MARKS.contains(character)
}

/// Whether the lexicons spell no word with `character`, and no word ends at
/// it either.
fn is_stray(character: char) -> bool {
    !(character.is_alphanumeric()
        || is_word(character)
        || SPELLED_WITH.contains(character)
        || PUNCTUATION.iter().any(|(from, _)| *from == character))
}

/// `text` with its punctuation as the marks the voice has symbols for, and
/// for each byte of that how many bytes of `text` had been read. Any other
/// symbol against a Latin letter or a digit is left out, as a word with one
/// in it is in no lexicon.
fn punctuated(text: &str) -> (String, Vec<usize>) {
    let mut punctuated = String::with_capacity(text.len());
    let mut read = Vec::with_capacity(text.len());
    for (at, character) in text.char_indices() {
        if is_stray(character) {
            let after = text[at..].chars().find(|&next| !is_stray(next));
            let is_against_latin = |beside: char| beside.is_ascii_alphanumeric();
            if punctuated.ends_with(is_against_latin) || after.is_some_and(is_against_latin) {
                continue;
            }
        }
        match PUNCTUATION.iter().find(|(from, _)| *from == character) {
            Some((_, marks)) => punctuated.push_str(marks),
            None => punctuated.push(character),
        }
        read.resize(punctuated.len(), at + character.len_utf8());
    }
    (punctuated, read)
}

/// The characters of `words` that `tones` gives a tone, each with it, by the
/// byte it ends at in the words joined.
fn given(words: &[&str], tones: &[Option<u8>]) -> HashMap<usize, (char, u8)> {
    let mut end = 0;
    let characters = words.iter().flat_map(|word| word.chars());
    characters
        .zip(tones)
        .filter_map(|(character, tone)| {
            end += character.len_utf8();
            tone.map(|tone| (end, (character, tone)))
        })
        .collect()
}

/// A sentence as the voice reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spelled {
    /// The phoneme ids it is said as.
    pub ids: Vec<u32>,
    /// For each word, how many of the ids have been said by its end.
    pub ends: Vec<usize>,
}

/// What a sentence is read by before the network says it: the rules and
/// the lexicons.
#[derive(Debug)]
pub struct Text {
    rules: Rules,
    lexicon: Lexicon,
}

impl Text {
    /// Reads the lexicons, `word phoneme phoneme ...` files, against the
    /// symbols a checkpoint's `config.json` lists, a later one's entries
    /// winning, and the rules, each an `OpenFst` binary.
    ///
    /// # Errors
    ///
    /// The configuration lists no symbols, a lexicon is not UTF-8, or a
    /// rule file is not a transducer.
    pub fn read(config: &[u8], lexicons: &[&[u8]], rules: &[&[u8]]) -> Result<Self, Error> {
        Ok(Self {
            rules: Rules::read(rules)?,
            lexicon: Lexicon::read(config, lexicons)?,
        })
    }

    /// `words`, which are a sentence in order and whole, as the voice
    /// reads them, and where each word's phonemes end.
    ///
    /// `tones` holds the tone to say each of their characters in, where it
    /// is not the lexicons', and may be empty for none. One given inside a
    /// phrase the lexicons hold is passed over, since they hold it as it is
    /// said.
    #[must_use]
    pub fn spell(&self, words: &[&str], tones: &[Option<u8>]) -> Spelled {
        let spelled = spell_out(&words.concat(), Script::Simplified);
        let (ruled, read_of_spelled) = self.rules.rewrite_aligned(&spelled.text);
        let (marked, read_of_ruled) = punctuated(&ruled);
        let read = composed(&composed(&read_of_ruled, &read_of_spelled), &spelled.read);
        let Placed {
            mut ids,
            bytes,
            last_tones,
        } = self.lexicon.placed(&marked);
        let given = given(words, tones);
        for at in last_tones {
            let byte = bytes[at];
            // What a rule writes is read for a character it is not.
            if let Some(&(character, tone)) = given.get(&read[byte])
                && marked[byte..].starts_with(character)
            {
                self.lexicon.retone(&mut ids[at], tone);
            }
        }
        let ends = word_ends(words);
        let said_for: Vec<usize> = bytes
            .iter()
            .map(|&byte| word_at(&ends, read[byte]))
            .collect();
        let ends = (0..words.len())
            .map(|word| said_for.partition_point(|&of| of <= word))
            .collect();
        Spelled { ids, ends }
    }

    /// The ids of the marks an utterance is cut after, the best kind first.
    pub(super) fn breaks(&self) -> [Vec<u32>; 3] {
        BREAKS.map(|marks| self.lexicon.ids_of(marks))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::text::rewriting;

    /// Symbols standing for the sounds, so a spelling reads at a glance.
    const CONFIG: &str = r#"{"vocab": {"h": 1, "b": 2, "f": 3, "z": 4, "w": 5, "n": 6, ",": 7,
        "1": 11, "2": 12, "3": 13, "A": 14, "4": 15, "5": 16}}"#;
    const LEXICON: &str =
        "好 h 3\n百 b 3\n分 f 1\n之 z 1\n五 w 3\n你 n 3\n你好 n 2 h 3\n好儿 h 3\n吧 b 5\nAI A\n";

    fn text() -> Text {
        let five = rewriting(b'5', "五".as_bytes());
        Text::read(CONFIG.as_bytes(), &[LEXICON.as_bytes()], &[&five]).expect("the fixture")
    }

    #[test]
    fn a_sign_and_what_a_rule_writes_are_said_for_the_number_they_are_read_for() {
        let spelled = text().spell(&["好", "5", "%", "，", "你好"], &[]);

        let said = [
            &[1, 13][..],
            &[2, 13, 3, 11, 4, 11, 5, 13],
            &[7],
            &[6, 12, 1, 13],
        ];
        assert_eq!(spelled.ids, said.concat());
        assert_eq!(spelled.ends, [2, 10, 10, 11, 15]);
    }

    #[test]
    fn a_word_is_said_whatever_symbol_is_against_it() {
        let said = |words: &[&str]| text().spell(words, &[]).ids;

        for quoted in [
            ["\"", "AI", "\""],
            ["'", "AI", "'"],
            ["\u{201c}", "AI", "\u{201d}"],
        ] {
            assert_eq!(said(&quoted), [14], "{quoted:?}");
        }
        assert_eq!(said(&["[", "AI", "]"]), [7, 14, 7]);
        assert_eq!(
            text().spell(&["好", "\"", "AI", "\""], &[]).ends,
            [2, 2, 3, 3]
        );
    }

    /// A character is said in the tone given for it where it is read alone
    /// or ends a phrase, unless it is neutral. Inside a phrase the lexicon
    /// has the tone, and what is written for a sign or a digit has its own.
    #[test]
    fn a_tone_given_for_a_character_is_the_one_it_is_said_in() {
        let said = |words: &[&str], tones: &[Option<u8>]| {
            let is_tone = |id: &u32| (11..=16).contains(id) && *id != 14;
            let mut tones = text().spell(words, tones).ids;
            tones.retain(is_tone);
            tones
        };

        assert_eq!(said(&["好", "好"], &[Some(2), None]), [12, 13]);
        let phrase = ["你好", "好"];
        assert_eq!(said(&phrase, &[None, Some(2), None]), [12, 12, 13]);
        assert_eq!(said(&phrase, &[Some(4), None, None]), [12, 13, 13]);
        assert_eq!(said(&["吧", "好"], &[Some(4), Some(4)]), [16, 15]);
        // 百分之五, all four read for 五.
        assert_eq!(said(&["五", "%"], &[Some(4), None]), [13, 11, 11, 15]);
        // A rule writes 五 for it.
        assert_eq!(said(&["5"], &[Some(4)]), [13]);
        assert_eq!(said(&["好"], &[]), [13]);
    }

    #[test]
    fn a_phrase_across_two_words_is_split_where_its_tones_say() {
        assert_eq!(text().spell(&["你", "好"], &[]).ends, [2, 4]);
        assert_eq!(text().spell(&["好", "儿"], &[]).ends, [0, 2]);
        assert_eq!(text().spell(&[], &[]), Spelled::default());
    }

    #[test]
    fn every_full_width_mark_becomes_one_the_voice_has() {
        assert_eq!(
            punctuated("好，好、好：好；好。好？好！好…").0,
            "好,好,好,好;好.好?好!好..."
        );
    }

    #[test]
    fn a_bracket_is_a_comma_and_what_a_mark_becomes_is_read_with_it() {
        let (text, read) = punctuated("（AI）好…");

        assert_eq!(text, ",AI,好...");
        assert_eq!(read, [3, 4, 5, 8, 11, 11, 11, 14, 14, 14]);
    }

    #[test]
    fn a_symbol_against_a_latin_word_is_left_out_and_one_between_characters_is_not() {
        for (text, marked) in [
            ("說\"AI\"很", "說AI很"),
            ("\u{201c}\u{2018}AI\u{2019}\u{201d}", "AI"),
            ("[AI]／A/B", ",AI,,A,B"),
            ("$AI*", "AI"),
            ("don't well-known", "don't well-known"),
            ("「AI」好·好", "「AI」好·好"),
        ] {
            assert_eq!(punctuated(text).0, marked, "for {text}");
        }
        assert_eq!(punctuated("好\"AI").1, [3, 3, 3, 5, 6]);
    }
}

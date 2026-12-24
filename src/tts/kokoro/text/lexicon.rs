//! A voice's lexicons: the phonemes of every word and phrase it can say,
//! and the reading of a text as the longest runs of words found there.

use std::collections::HashMap;

use serde::Deserialize;

use super::is_mark;
#[cfg(test)]
use super::punctuated;
use crate::tts::Error;

/// What separates one Latin word from the next, and the symbol any of
/// them is read as.
const SPACES: [char; 4] = [' ', '\t', '\n', '\r'];
const SPACE: &str = " ";

/// What closes each syllable of a Chinese entry: its tone.
const TONES: &str = "12345";
const NEUTRAL: u8 = 5;

/// A lexicon line this begins is passed over.
const COMMENT: char = '#';

/// What joins the parts of a word, which are looked up one at a time when
/// the word has no entry whole.
const HYPHEN: char = '-';

/// What a word may be quoted in, as well as spelled with.
const APOSTROPHE: char = '\'';

/// The part of a checkpoint's `config.json` the lexicons are read against.
#[derive(Deserialize)]
struct Symbols {
    /// The id of every symbol the checkpoint was trained with.
    vocab: HashMap<char, u32>,
}

/// The words a voice can say, and the phonemes each is said as.
#[derive(Debug)]
pub(super) struct Lexicon {
    /// Phoneme ids by spelling, lowercased.
    entries: HashMap<String, Vec<u32>>,
    vocab: HashMap<char, u32>,
    /// The ids of the tones, which close a Chinese entry's syllables.
    tones: Vec<u32>,
    /// Words the longest entry of the last lexicon spans, which is as many
    /// as are tried as one phrase.
    window: usize,
}

/// Phoneme ids, each with the byte of the text it is said for.
#[derive(Debug, Default)]
pub(super) struct Placed {
    pub(super) ids: Vec<u32>,
    pub(super) bytes: Vec<usize>,
    /// Which of the ids are the tone of a Chinese entry's last character,
    /// which is all the entry leaves to what is said after it. An entry
    /// whose tones do not number its characters, as 好儿, has none.
    pub(super) last_tones: Vec<usize>,
}

impl Placed {
    fn push(&mut self, ids: impl IntoIterator<Item = u32>, byte: usize) {
        for id in ids {
            self.ids.push(id);
            self.bytes.push(byte);
        }
    }
}

impl Lexicon {
    /// Reads `word phoneme phoneme ...` files against the symbols a
    /// checkpoint's `config.json` lists. Where two files spell the same
    /// word, the later one's entry is the one kept.
    ///
    /// # Errors
    ///
    /// The configuration lists no symbols, or a lexicon is not UTF-8.
    pub(super) fn read(config: &[u8], lexicons: &[&[u8]]) -> Result<Self, Error> {
        let Symbols { vocab } = serde_json::from_slice(config).map_err(Error::Config)?;
        let mut entries = HashMap::new();
        let mut window = 1;
        for (at, lexicon) in lexicons.iter().enumerate() {
            let lexicon = std::str::from_utf8(lexicon)
                .map_err(|why| Error::Tokenizer(format!("lexicon {at}: {why}")))?;
            window = 1;
            for (word, phonemes) in lexicon.lines().filter_map(entry) {
                let spelling = word.to_lowercase();
                window = window.max(span(&spelling));
                entries.insert(spelling, ids_of(phonemes, &vocab));
            }
        }
        let tones = TONES.chars().filter_map(|tone| vocab.get(&tone).copied());
        Ok(Self {
            entries,
            tones: tones.collect(),
            vocab,
            window,
        })
    }

    /// The phoneme ids `text` is said as. Each word is read as part of the
    /// longest phrase the lexicons hold, and one they do not hold is left
    /// out.
    #[cfg(test)]
    fn tokens(&self, text: &str) -> Vec<u32> {
        let (text, _) = punctuated(text);
        self.placed(&text).ids
    }

    /// The same of a text already punctuated, each id with the byte of
    /// `text` it is said for: where its word starts, or, in a phrase of
    /// Chinese characters, where the character whose syllable it is in
    /// starts. A phrase whose tones do not number its characters is said
    /// for its last.
    pub(super) fn placed(&self, text: &str) -> Placed {
        let words = words(text);
        let mut placed = Placed::default();
        let mut at = 0;
        while at < words.len() {
            at += self.read_into(&mut placed, &words[at..]);
        }
        placed
    }

    /// The ids of those of `symbols` the checkpoint has.
    pub(super) fn ids_of(&self, symbols: &str) -> Vec<u32> {
        symbols
            .chars()
            .filter_map(|symbol| self.vocab.get(&symbol).copied())
            .collect()
    }

    /// Makes `id`, a tone's, that of `tone`, from 1 to 5. A neutral one is
    /// left as it is: the lexicons know a character is unstressed where a
    /// dictionary may not.
    pub(super) fn retone(&self, id: &mut u32, tone: u8) {
        let id_of = |tone: u8| self.vocab.get(&char::from(b'0' + tone)).copied();
        if id_of(NEUTRAL) != Some(*id)
            && let Some(said) = id_of(tone)
        {
            *id = said;
        }
    }

    /// Reads what `words`, each with where it starts, begin with into
    /// `placed`, and says how many of them that was.
    fn read_into(&self, placed: &mut Placed, words: &[(usize, &str)]) -> usize {
        let (start, word) = words[0];
        if word.starts_with(SPACES) {
            placed.push(self.ids_of(SPACE), start);
            return 1;
        }
        if word.starts_with(is_mark) {
            placed.push(self.ids_of(word), start);
            return 1;
        }
        let (phrase, ends) = phrase(&words[..words.len().min(self.window)]);
        let found = ends
            .iter()
            .enumerate()
            .rev()
            .find_map(|(last, &end)| Some((last + 1, self.entries.get(&phrase[..end])?)));
        if let Some((read, phonemes)) = found {
            self.place_phrase(placed, phonemes, &words[..read]);
            return read;
        }
        for part in word.split(HYPHEN) {
            if let Some(phonemes) = self.part(part) {
                placed.push(phonemes.iter().copied(), start);
            } else {
                tracing::debug!(word = part, "not in the lexicons, so not spoken");
            }
        }
        1
    }

    /// The phonemes of a part of a word, as it is or out of its quotes.
    fn part(&self, part: &str) -> Option<&Vec<u32>> {
        let part = part.to_lowercase();
        let quoted = || self.entries.get(part.trim_matches(APOSTROPHE));
        self.entries.get(&part).or_else(quoted)
    }

    /// Places the phonemes of a phrase of `words`: a syllable to each of
    /// its Chinese characters, where its tones number them, and otherwise
    /// all of them at its last word.
    fn place_phrase(&self, placed: &mut Placed, phonemes: &[u32], words: &[(usize, &str)]) {
        let last = words.len() - 1;
        let syllables = phonemes.iter().filter(|id| self.tones.contains(id)).count();
        if syllables != words.len() || !words.iter().all(|(_, word)| word.starts_with(is_cjk)) {
            placed.push(phonemes.iter().copied(), words[last].0);
            return;
        }
        let mut syllable = 0;
        for &id in phonemes {
            placed.push([id], words[syllable].0);
            if self.tones.contains(&id) {
                syllable = (syllable + 1).min(last);
            }
        }
        let last_tone = placed.ids.iter().rposition(|id| self.tones.contains(id));
        placed.last_tones.extend(last_tone);
    }
}

/// A lexicon line as its word and its phonemes, if it is an entry.
fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    if line.starts_with(COMMENT) {
        return None;
    }
    let (word, phonemes) = line.split_once(char::is_whitespace)?;
    (!phonemes.trim().is_empty()).then_some((word, phonemes))
}

/// The ids of an entry's phonemes. One written as several characters is
/// that many symbols, unless it ends in a Latin letter or a digit, when it
/// would be one symbol and no checkpoint has such a one.
fn ids_of(phonemes: &str, vocab: &HashMap<char, u32>) -> Vec<u32> {
    phonemes
        .split_whitespace()
        .filter(|phoneme| {
            phoneme.chars().nth(1).is_none()
                || !phoneme.ends_with(|last: char| last.is_ascii_alphanumeric())
        })
        .flat_map(str::chars)
        .filter_map(|symbol| vocab.get(&symbol).copied())
        .collect()
}

/// The words a spelling counts as: one for each CJK character or mark, and
/// one for each run of other letters and digits.
fn span(spelling: &str) -> usize {
    let mut words = 0;
    let mut within_a_run = false;
    for character in spelling.chars() {
        let continues = character.is_alphanumeric() && !is_cjk(character);
        if !(continues && within_a_run) {
            words += 1;
        }
        within_a_run = continues;
    }
    words
}

/// `text` as the words it is looked up by, each with where it starts:
/// each CJK character, each mark and each space alone, and each run of
/// anything else. A space directly after a mark, or at either end, is not
/// a word.
fn words(text: &str) -> Vec<(usize, &str)> {
    let mut words: Vec<(usize, &str)> = Vec::new();
    let mut began = None;
    for (at, character) in text.char_indices() {
        let is_space = SPACES.contains(&character);
        if !is_word(character) {
            began.get_or_insert(at);
            continue;
        }
        if let Some(start) = began.take() {
            words.push((start, &text[start..at]));
        }
        let follows_a_mark = words
            .last()
            .is_none_or(|(_, last)| last.starts_with(is_mark));
        if !(is_space && follows_a_mark) {
            words.push((at, &text[at..at + character.len_utf8()]));
        }
    }
    if let Some(start) = began {
        words.push((start, &text[start..]));
    }
    while words
        .last()
        .is_some_and(|(_, last)| last.starts_with(SPACES))
    {
        words.pop();
    }
    words
}

/// `words` joined as an entry would spell them, lowercased, and where in
/// that each word ends: nothing between two CJK characters, a space
/// between any other two.
fn phrase(words: &[(usize, &str)]) -> (String, Vec<usize>) {
    let mut phrase = String::new();
    let mut ends = Vec::with_capacity(words.len());
    for (_, word) in words {
        let joins = phrase.chars().next_back().is_some_and(is_cjk) && word.starts_with(is_cjk);
        if !(phrase.is_empty() || joins) {
            phrase.push(' ');
        }
        phrase.extend(word.chars().flat_map(char::to_lowercase));
        ends.push(phrase.len());
    }
    (phrase, ends)
}

/// Whether `character` is a word by itself, and so ends the one before it.
pub(super) fn is_word(character: char) -> bool {
    SPACES.contains(&character) || is_mark(character) || is_cjk(character)
}

/// Whether a character is one the lexicons spell words with one at a
/// time: Chinese, Japanese and Korean, with the punctuation of their
/// blocks.
const fn is_cjk(character: char) -> bool {
    matches!(
        character as u32,
        0x1100..=0x11FF
            | 0x2E80..=0xA4CF
            | 0xA840..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF65..=0xFFDC
            | 0x2_0000..=0x2_FFFF
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"{"vocab": {" ": 16, ",": 3, ".": 4, "h": 50, "i": 51, "w": 65,
        "ㄋ": 73, "ㄏ": 88, "ㄠ": 108, "ㄧ": 127, "2": 172, "3": 169}}"#;

    const ENGLISH: &str = "# a comment\nHi h i\nwell w\n";
    const CHINESE: &str = "你 ㄋ ㄧ 3\n好 ㄏ ㄠ 3\n你好 ㄋㄧ 2 ㄏ ㄠ 3\nwell w i\n";

    const NI: [u32; 3] = [73, 127, 169];
    const HAO: [u32; 3] = [88, 108, 169];

    fn lexicon() -> Lexicon {
        Lexicon::read(CONFIG.as_bytes(), &[ENGLISH.as_bytes(), CHINESE.as_bytes()])
            .expect("two lexicons")
    }

    #[test]
    fn a_phrase_is_read_before_the_words_in_it() {
        assert_eq!(lexicon().tokens("你好"), [73, 127, 172, 88, 108, 169]);
    }

    #[test]
    fn a_word_no_lexicon_holds_is_left_out() {
        assert_eq!(lexicon().tokens("你們好zzz"), [NI, HAO].concat());
        assert_eq!(lexicon().tokens("「你」"), NI);
    }

    #[test]
    fn a_space_after_a_mark_or_at_an_end_makes_no_token() {
        assert_eq!(
            lexicon().tokens(" hi, hi hi "),
            [50, 51, 3, 50, 51, 16, 50, 51]
        );
        assert_eq!(lexicon().tokens("hi ,hi"), [50, 51, 16, 3, 50, 51]);
    }

    #[test]
    fn punctuation_is_read_as_the_marks_the_voice_has() {
        assert_eq!(
            lexicon().tokens("你，好。"),
            [&NI[..], &[3], &HAO, &[4]].concat()
        );
        assert_eq!(lexicon().tokens("你…"), [&NI[..], &[4, 4, 4]].concat());
    }

    #[test]
    fn a_word_is_looked_up_lowercased_and_the_later_lexicon_wins() {
        assert_eq!(lexicon().tokens("HI Well"), [50, 51, 16, 65, 51]);
    }

    #[test]
    fn a_hyphenated_word_without_an_entry_is_read_part_by_part() {
        assert_eq!(lexicon().tokens("hi-hi"), [50, 51, 50, 51]);
        assert_eq!(lexicon().tokens("hi-zzz"), [50, 51]);
    }

    #[test]
    fn a_quoted_word_is_read_out_of_its_quotes() {
        assert_eq!(
            lexicon().tokens("'hi' 'hi-well'"),
            [50, 51, 16, 50, 51, 65, 51]
        );
    }

    #[test]
    fn any_space_is_read_as_the_one_the_voice_has() {
        assert_eq!(lexicon().tokens("hi\thi"), [50, 51, 16, 50, 51]);
    }

    #[test]
    fn no_more_words_are_tried_as_a_phrase_than_the_last_lexicon_spells() {
        assert_eq!(lexicon().window, 2);
        assert_eq!(span("你好ok 一"), 5);
    }

    #[test]
    fn a_configuration_without_symbols_is_an_error() {
        assert!(matches!(Lexicon::read(b"{}", &[]), Err(Error::Config(_))));
    }
}

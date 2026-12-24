//! The tone a syllable is said in between its neighbours, where that is not
//! its citation tone, the one a dictionary writes.
//!
//! Kokoro is told these tones, and its clips are kept under which reading of
//! a text they are of, so a change to a rule here, or to the table of common
//! readings, raises `Kokoro::READINGS`.

use std::ops::Range;

const LEVEL: u8 = 1;
const RISING: u8 = 2;
const DIPPING: u8 = 3;
const FALLING: u8 = 4;

/// Characters in two words together, at most, for a third tone that ends
/// the first to change before the second.
const FOOT: usize = 3;

/// What 一 comes after as part of a number or an ordinal rather than as a
/// count: a numeral or a decimal point, in either script, or 第. The voice
/// `PrimeTTS` keeps this table and the next for itself, since `tts` names no
/// other module.
const COUNTED_AFTER: &str = "零〇一二三四五六七八九十百千萬億兩點第.\
    \u{4e07}\u{4ebf}\u{4e24}\u{70b9}";

/// What 一 comes before as one of a row of digits, 一九四九, or as the first
/// of a series, 一月, 一樓, 一流.
const COUNTED_BEFORE: &str = "零〇一二三四五六七八九十點月號樓流級壘階旬哥\
    \u{70b9}\u{53f7}\u{697c}\u{7ea7}\u{5792}\u{9636}";

/// The measure 一 rises before whatever tone a dictionary writes it in,
/// often the neutral one: 一個 is `yí ge`.
const MEASURE: [char; 2] = ['個', '\u{4e2a}'];

/// Words that follow on, each a syllable a character. A mark is a word with
/// no tone, and so parts the ones either side of it.
#[derive(Debug, Default)]
pub struct Run {
    /// Each character, and its citation tone, 1 to 5, where it has one.
    syllables: Vec<(char, Option<u8>)>,
    /// Which of them are each word's, none of which is empty.
    words: Vec<Range<usize>>,
}

impl Run {
    /// Adds `word` after the words before it. `tones` holds the citation
    /// tone of each of its characters.
    pub fn push(&mut self, word: &str, tones: impl IntoIterator<Item = Option<u8>>) {
        let start = self.syllables.len();
        self.syllables.extend(word.chars().zip(tones));
        if start < self.syllables.len() {
            self.words.push(start..self.syllables.len());
        }
    }

    /// The tones as a textbook writes them: 一 and 不 in the tone they are
    /// said in, everything else in its citation tone.
    #[must_use]
    pub fn written(&self) -> Vec<Option<u8>> {
        let mut said: Vec<Option<u8>> = self.syllables.iter().map(|&(_, tone)| tone).collect();
        for word in &self.words {
            for at in word.clone() {
                let ends_longer = word.len() > 1 && at + 1 == word.end;
                said[at] = self.said_before_the_next(at, ends_longer);
            }
        }
        said
    }

    /// The tones as they are said: those of [`written`](Self::written), and
    /// a third tone before a third rising.
    ///
    /// It rises inside a word, a word of four taken as two halves, and then
    /// between two words that are short enough together, from the last pair
    /// back, by how the second is said: 小老虎 is 3 2 3, since 老 has risen.
    #[must_use]
    pub fn spoken(&self) -> Vec<Option<u8>> {
        let mut said = self.written();
        for word in &self.words {
            for next in word.clone().skip(1) {
                let halves = word.len() == 4 && next == word.start + 2;
                if !halves && self.is_dipping(next - 1) && self.is_dipping(next) {
                    said[next - 1] = Some(RISING);
                }
            }
        }
        for pair in self.words.windows(2).rev() {
            let (word, next) = (&pair[0], &pair[1]);
            let last = next.start - 1;
            if word.len() + next.len() <= FOOT
                && self.is_dipping(last)
                && said[next.start] == Some(DIPPING)
            {
                said[last] = Some(RISING);
            }
        }
        said
    }

    fn is_dipping(&self, at: usize) -> bool {
        self.syllables[at].1 == Some(DIPPING)
    }

    /// The tone of the character at `at`, changed by the one after it where
    /// it is 一 or 不. A 一 that ends a longer word keeps its own: 統一.
    fn said_before_the_next(&self, at: usize, ends_longer: bool) -> Option<u8> {
        let (character, tone) = self.syllables[at];
        let tone = tone?;
        let after = self.syllables.get(at + 1);
        let after_tone = after.and_then(|&(_, tone)| tone);
        let said = match (character, tone) {
            ('不', FALLING) if after_tone == Some(FALLING) => RISING,
            ('一', LEVEL) if ends_longer || self.is_counted(at) => LEVEL,
            ('一', LEVEL) if after.is_some_and(|(after, _)| MEASURE.contains(after)) => RISING,
            ('一', LEVEL) => match after_tone {
                Some(FALLING) => RISING,
                Some(LEVEL..=DIPPING) => FALLING,
                _ => LEVEL,
            },
            _ => tone,
        };
        Some(said)
    }

    /// Whether the 一 at `at` is a numeral counted rather than said with
    /// sandhi: 十一, 第一, 一九四九, or the first of a series, as 一月.
    fn is_counted(&self, at: usize) -> bool {
        let before = at.checked_sub(1).map(|before| self.syllables[before].0);
        let after = self.syllables.get(at + 1);
        before.is_some_and(|said| said.is_ascii_digit() || COUNTED_AFTER.contains(said))
            || after.is_some_and(|&(said, _)| COUNTED_BEFORE.contains(said))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words, each character with its citation tone, then the tones they
    /// are written in and the tones they are said in.
    const RUNS: &[(&str, &str, &str)] = &[
        ("不4 是4", "24", "24"),
        ("不4是4", "24", "24"),
        ("不4 好3", "43", "43"),
        ("我3 不4", "34", "34"),
        ("一1定4", "24", "24"),
        ("一1 天1", "41", "41"),
        ("一1 年2", "42", "42"),
        ("一1起3", "43", "43"),
        ("一1", "1", "1"),
        // 個 is neutral in the word and falling alone.
        ("一1個5", "25", "25"),
        ("一1 個4", "24", "24"),
        // Ends a longer word, so what follows does not change it.
        ("統3一1 是4", "314", "314"),
        ("萬4一1 有3", "413", "413"),
        // Counted.
        ("第4一1 天1", "411", "411"),
        ("二4 十2一1 個4", "4214", "4214"),
        ("第4 一1 次4", "414", "414"),
        ("一1九3", "13", "13"),
        ("一1月4", "14", "14"),
        ("一1\u{697c}2", "12", "12"),
        // Inside a word.
        ("你3好3", "33", "23"),
        ("展3覽3館3", "333", "223"),
        ("一1了3百3了3", "4333", "4323"),
        // Between words.
        ("很3 有3", "33", "23"),
        ("好3 喜3歡1", "331", "231"),
        ("老3虎3 跑3", "333", "223"),
        ("小3 老3虎3", "333", "323"),
        ("我3 很3 好3", "333", "323"),
        ("我3 也3 想3 走3", "3333", "2323"),
        // Too long together.
        ("影3響3 統3一1", "3331", "2331"),
        // A neutral tone, or none, changes nothing and is not changed.
        ("我3 的5", "35", "35"),
        ("很3 ，0 有3", "3-3", "3-3"),
        ("不4 ，0 是4", "4-4", "4-4"),
        ("我3 G0", "3-", "3-"),
    ];

    fn run(words: &str) -> Run {
        let mut run = Run::default();
        for cited in words.split(' ') {
            let word: String = cited.chars().step_by(2).collect();
            let tones = cited.chars().skip(1).step_by(2);
            run.push(
                &word,
                tones.map(|tone| "12345".contains(tone).then(|| tone as u8 - b'0')),
            );
        }
        run
    }

    fn digits(tones: &[Option<u8>]) -> String {
        let digit = |tone: &Option<u8>| tone.map_or('-', |tone| char::from(b'0' + tone));
        tones.iter().map(digit).collect()
    }

    #[test]
    fn each_syllable_takes_the_tone_its_neighbours_give_it() {
        for &(words, written, spoken) in RUNS {
            let run = run(words);
            assert_eq!(digits(&run.written()), written, "{words} written");
            assert_eq!(digits(&run.spoken()), spoken, "{words} spoken");
        }
    }

    #[test]
    fn a_run_of_no_words_or_of_an_empty_one_has_no_tones() {
        assert_eq!(Run::default().spoken(), []);
        let mut run = Run::default();
        run.push("", []);
        run.push("你", [Some(DIPPING)]);
        run.push("", []);
        run.push("好", [Some(DIPPING)]);
        assert_eq!(run.spoken(), [Some(RISING), Some(DIPPING)]);
    }
}

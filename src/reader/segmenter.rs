//! Cutting a sentence into words, against a lexicon the dictionaries supply.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use crate::dictionary::fold;
use jieba_rs::{Jieba, TokenizeMode};
use rustc_hash::FxBuildHasher;

/// How common a word is, folded, one `word TAB weight` a line, as
/// `scripts/weight-table.py` writes it. A route through a sentence scores
/// the sum of its words' `ln(weight / total)`, so two common words outweigh
/// a rare compound that swallows them; CC-CEDICT's own headwords are raised
/// in it so that none is cut apart.
const WEIGHTS: &str = include_str!("../../assets/frequency/weights.tsv");

/// A word no sentence holds, since jieba looks words up only within runs of
/// ideographs and letters. It weighs the table's total, so a lexicon's total
/// is never below the one the table's raises were reckoned against, however
/// few words the dictionaries give it.
const BALLAST: &str = "\0";

/// The table, and the sum of its weights.
fn table() -> &'static (HashMap<&'static str, usize, FxBuildHasher>, usize) {
    static TABLE: OnceLock<(HashMap<&str, usize, FxBuildHasher>, usize)> = OnceLock::new();
    TABLE.get_or_init(|| {
        let lines = WEIGHTS.lines().filter(|line| !line.starts_with('#'));
        let mut weights = HashMap::with_capacity_and_hasher(lines.clone().count(), FxBuildHasher);
        weights.extend(lines.map(|line| {
            let (word, weight) = line.split_once('\t').expect("a word and its weight");
            (word, weight.parse().expect("a weight"))
        }));
        let total = weights.values().sum();
        (weights, total)
    })
}

/// The table's weight for `word`, a folded headword, or 1 for a word it
/// lacks. A word's weight is its own, so the order the dictionaries arrive
/// in cannot change a cut.
fn weight(weights: &HashMap<&str, usize, FxBuildHasher>, word: &str) -> usize {
    weights.get(word).copied().unwrap_or(1)
}

/// Whether to group unknown characters into guessed words. Off: the model
/// behind it was trained on Simplified text, and this reader's is
/// Traditional, so its guesses would be statistics about another script.
/// What the lexicon lacks falls out as single characters, each of which the
/// dictionary can still answer for.
const USE_HIDDEN_MARKOV: bool = false;

/// A word segmenter whose lexicon is the dictionaries' headwords, folded,
/// each weighed by how common it is: of the ways to cut a sentence, the one
/// whose words are likeliest together wins.
///
/// A sentence is folded before it is cut, so a Traditional text splits on a
/// Simplified-only dictionary's words and the reverse; its spans are carried
/// back to the sentence as written, a character being one character either
/// way.
#[derive(Debug)]
pub struct Segmenter {
    jieba: Jieba,
}

impl Segmenter {
    /// Builds a segmenter over `words`, which are folded headwords.
    #[must_use]
    pub fn new<'a>(words: impl IntoIterator<Item = &'a str>) -> Self {
        let mut jieba = Jieba::empty();
        jieba.add_word(BALLAST, Some(table().1), None);
        let mut segmenter = Self { jieba };
        segmenter.add(words);
        segmenter
    }

    /// Whether the lexicon holds `word`, folded as its words are.
    #[must_use]
    pub fn holds(&self, word: &str) -> bool {
        self.jieba.has_word(&fold(word))
    }

    /// Adds `words`, folded headwords, to the lexicon. A word given twice
    /// only has its weight set again, which is the same weight.
    pub fn add<'a>(&mut self, words: impl IntoIterator<Item = &'a str>) {
        let weights = &table().0;
        for word in words {
            self.jieba.add_word(word, Some(weight(weights, word)), None);
        }
    }

    /// The byte spans of a sentence's words, in order. Punctuation and
    /// whitespace come back as spans of their own, so the spans tile the
    /// sentence.
    #[must_use]
    pub fn segment(&self, sentence: &str) -> Vec<Range<usize>> {
        // A token's start and end count characters, which folding keeps.
        let at: Vec<usize> = sentence
            .char_indices()
            .map(|(at, _)| at)
            .chain([sentence.len()])
            .collect();
        self.jieba
            .tokenize(&fold(sentence), TokenizeMode::Default, USE_HIDDEN_MARKOV)
            .into_iter()
            .map(|token| at[token.start]..at[token.end])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::dictionary::Dictionary;

    use super::*;
    use crate::reader::test_fixture::dictionary;

    fn segmenter() -> (Dictionary, Segmenter) {
        let dictionary = dictionary();
        let segmenter = Segmenter::new(dictionary.keys());
        (dictionary, segmenter)
    }

    fn words(sentence: &str) -> Vec<&str> {
        cut(&segmenter().1, sentence)
    }

    fn cut<'a>(segmenter: &Segmenter, sentence: &'a str) -> Vec<&'a str> {
        segmenter
            .segment(sentence)
            .into_iter()
            .map(|span| &sentence[span])
            .collect()
    }

    #[test]
    fn a_compound_in_the_lexicon_stays_whole() {
        assert_eq!(words("你好"), ["你好"]);
        assert_eq!(words("朗讀"), ["朗讀"]);
    }

    #[test]
    fn common_words_outweigh_a_rare_compound_that_swallows_them() {
        let segmenter = Segmenter::new(["的", "人", "都", "人都"]);
        assert_eq!(cut(&segmenter, "的人都"), ["的", "人", "都"]);
    }

    #[test]
    fn a_listed_word_weighs_its_count_and_an_unlisted_one_weighs_1() {
        let (weights, _) = table();
        assert_eq!(weight(weights, "人"), 313_209);
        assert_eq!(weight(weights, "人都"), 1);
        let written = WEIGHTS.lines().filter(|line| !line.starts_with('#'));
        assert_eq!(weights.len(), written.count(), "a word written twice");
        assert!(weights.len() > 40_000, "{}", weights.len());
    }

    #[test]
    fn overlapping_candidates_resolve_to_the_likeliest_words() {
        assert_eq!(words("今天天氣很好"), ["今天", "天氣", "很", "好"]);
    }

    #[test]
    fn what_the_lexicon_lacks_falls_out_as_single_characters() {
        assert_eq!(words("蘿蔔"), ["蘿", "蔔"]);
    }

    #[test]
    fn simplified_input_segments_from_the_same_lexicon() {
        assert_eq!(words("天气"), ["天气"]);
    }

    #[test]
    fn the_spans_tile_the_sentence() {
        let sentence = "你好，世界";
        let (_, segmenter) = segmenter();
        let spans = segmenter.segment(sentence);
        let mut covered = 0;
        for span in &spans {
            assert_eq!(span.start, covered);
            covered = span.end;
        }
        assert_eq!(covered, sentence.len());
    }

    #[test]
    fn every_word_found_is_one_the_dictionary_can_answer_for() {
        let (dictionary, segmenter) = segmenter();
        let sentence = "今天天氣很好";
        for span in segmenter.segment(sentence) {
            assert_ne!(dictionary.look_up(&sentence[span]), []);
        }
    }

    #[test]
    fn a_traditional_text_splits_on_a_simplified_headword() {
        let segmenter = Segmenter::new(["银行", "音乐"]);
        let sentence = "銀行音樂";
        let words: Vec<&str> = segmenter
            .segment(sentence)
            .into_iter()
            .map(|span| &sentence[span])
            .collect();
        assert_eq!(words, ["銀行", "音樂"]);
    }

    /// 𠀾 is four bytes and folds to itself, 錢 is three and folds to 钱, so
    /// a span carried back by byte offset rather than by character would
    /// land inside one of them.
    #[test]
    fn spans_land_on_the_text_as_written_across_wider_characters() {
        let segmenter = Segmenter::new(["钱包"]);
        let sentence = "𠀾錢包a";
        let words: Vec<&str> = segmenter
            .segment(sentence)
            .into_iter()
            .map(|span| &sentence[span])
            .collect();
        assert_eq!(words, ["𠀾", "錢包", "a"]);
    }

    #[test]
    fn the_lexicon_holds_a_word_in_either_script_and_not_its_parts() {
        let segmenter = Segmenter::new(["银行"]);
        assert!(segmenter.holds("銀行"));
        assert!(segmenter.holds("银行"));
        assert!(!segmenter.holds("銀"));
    }
}

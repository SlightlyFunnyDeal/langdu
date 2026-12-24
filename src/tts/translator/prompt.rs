//! The turns a sentence is asked for inside.
//!
//! The checkpoint was trained to answer inside a chat template, so the
//! template is the contract rather than the raw encoding — and Qwen3's has
//! two forms. The thinking one lets the model reason before it answers; the
//! other opens the assistant's turn with an empty thought, which is how the
//! checkpoint is told not to. Translation wants the answer alone, so this
//! builds the second.

use crate::tts::Error;
use crate::tts::tokenizer::TextTokenizer;

/// What the model is told it is doing.
///
/// English rather than Chinese, because it is what the answer is to be in
/// and a small checkpoint follows the language it is instructed in.
const SYSTEM: &str = "You translate Chinese prose into natural, literary English. \
     Reply with the English translation of the sentence and nothing else.";

/// What precedes the sentence being asked about.
const ASKED: &str = "Translate this sentence:";

/// The tokens Qwen3's template is spelled with. A vocabulary lacking any of
/// them would write it out as text, and the model would read the
/// instructions as the thing to translate.
pub(super) const TEMPLATE_TOKENS: [&str; 4] = ["<|im_start|>", "<|im_end|>", "<think>", "</think>"];

/// The token that ends the assistant's turn, and so the translation.
pub(super) const ENDS_TURN: &str = "<|im_end|>";

/// The token that ends the document, which a checkpoint may draw instead.
pub(super) const ENDS_TEXT: &str = "<|endoftext|>";

/// The whole prompt as one string, in the template's non-thinking form.
///
/// The sentence is asked for alone. Given the sentences before it under a
/// heading of their own, the 0.6B translated them too, in a dozen of some
/// two hundred sentences of a novel, and the 1.7B did as well.
///
/// Written out rather than assembled from tokens, because what the
/// checkpoint was trained on is this text: the tokenizer is what turns the
/// control tokens in it back into single positions.
#[must_use]
pub(super) fn turns(sentence: &str) -> String {
    format!(
        "<|im_start|>system\n{SYSTEM}<|im_end|>\n\
         <|im_start|>user\n{ASKED}\n{sentence}<|im_end|>\n\
         <|im_start|>assistant\n<think>\n\n</think>\n\n"
    )
}

/// The prompt as the positions the model reads.
///
/// # Errors
///
/// The turns do not encode.
pub(super) fn encoded(tokenizer: &TextTokenizer, sentence: &str) -> Result<Vec<u32>, Error> {
    tokenizer.encode(&turns(sentence))
}

/// Tokens of English a character of Chinese is allowed.
///
/// Measured over literary Traditional prose through this checkpoint's own
/// vocabulary: an English rendering runs about 0.8 tokens per source
/// character, the same as the source itself does. The allowance is half as
/// much again, since what a cap costs when it is too small is a sentence cut
/// off mid-clause.
const TOKENS_PER_CHARACTER: f64 = 1.3;

/// Tokens allowed however short the sentence, so that a two-character line
/// is not held to two tokens of English.
const FLOOR: usize = 24;

/// How many tokens a batch may draw, which its longest sentence decides for
/// all of them — they are stepped together, so the shorter ones cost their
/// batchmate's length whatever they are allowed.
#[must_use]
pub(super) fn allowance(sentences: &[&str]) -> usize {
    sentences
        .iter()
        .map(|sentence| {
            let characters = sentence.chars().count() as f64;
            FLOOR + (characters * TOKENS_PER_CHARACTER) as usize
        })
        .max()
        .unwrap_or(FLOOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The template's non-thinking form, which is the one the checkpoint
    /// answers in a sentence rather than a paragraph of reasoning.
    #[test]
    fn the_assistant_turn_opens_with_an_empty_thought() {
        let written = turns("他走了出去。");

        assert!(
            written.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"),
            "{written}"
        );
    }

    #[test]
    fn the_sentence_is_asked_for_under_its_heading() {
        let written = turns("他走了出去。");

        assert!(
            written.contains(&format!("{ASKED}\n他走了出去。<|im_end|>")),
            "{written}"
        );
    }

    #[test]
    fn a_longer_sentence_is_allowed_more_tokens() {
        let short = allowance(&["他走了。"]);
        let long = allowance(&["字".repeat(100).as_str()]);

        assert_eq!(short, FLOOR + 5);
        assert_eq!(long, FLOOR + 130);
    }

    /// A batch is stepped together, so what the longest row may draw is what
    /// they all may.
    #[test]
    fn a_batch_is_allowed_what_its_longest_sentence_is() {
        let long = "字".repeat(50);

        assert_eq!(allowance(&["短。", &long]), FLOOR + 65);
    }
}

//! The Qwen3 text model: tokens in, a score for every token that could come
//! next out.
//!
//! It is the talker's own stack over one channel rather than two. What the
//! talker spends on a second embedding and a projection down from a wider
//! text vocabulary, this spends on nothing: a token is embedded at the width
//! the stack reads, and the head scores the vocabulary it was embedded from.

use burn::nn::{Embedding, EmbeddingConfig, Linear, LinearConfig, RmsNorm, RmsNormConfig};
use burn::prelude::*;

use crate::tts::decoder::{DecoderStack, StackState};
use crate::tts::translator::config::TranslatorConfig;

impl TranslatorConfig {
    /// Builds the model with uninitialised weights, for a loader to fill.
    ///
    /// A tied model is built without a head at all rather than with one to be
    /// filled from the embedding: the vocabulary is 151,936 rows of the
    /// stream's width, and a second copy of it is a fifth of the checkpoint
    /// held twice on the device.
    #[must_use]
    pub fn init(&self, device: &Device) -> TextModel {
        TextModel {
            embedding: EmbeddingConfig::new(self.vocab_size, self.hidden_size).init(device),
            stack: self.stack().init(device),
            norm: RmsNormConfig::new(self.hidden_size)
                .with_epsilon(self.rms_norm_eps)
                .init(device),
            head: (!self.tie_word_embeddings).then(|| {
                LinearConfig::new(self.hidden_size, self.vocab_size)
                    .with_bias(false)
                    .init(device)
            }),
        }
    }
}

/// A Qwen3 causal language model.
#[derive(Module, Debug)]
pub struct TextModel {
    embedding: Embedding,
    stack: DecoderStack,
    norm: RmsNorm,
    /// The output matrix, where the checkpoint was trained with one of its
    /// own. Tied, it is the embedding read the other way round.
    head: Option<Linear>,
}

impl TextModel {
    /// Scores the token that could follow each row, from the positions
    /// appended to what `state` already holds.
    ///
    /// Only the last position is scored, because only the last is what
    /// generation continues from — and the head is the one matmul of a step
    /// wide enough to be worth not doing 151,936 times over a prefill.
    ///
    /// # Panics
    ///
    /// Panics if `tokens` holds no positions.
    #[must_use]
    pub fn forward(&self, tokens: Tensor<2, Int>, state: &mut StackState) -> Tensor<2> {
        let [rows, appended] = tokens.dims();
        assert!(appended > 0, "a step must append at least one position");

        let hidden = self.stack.forward(self.embedding.forward(tokens), state);
        let last = self.norm.forward(hidden.narrow(1, appended - 1, 1));

        self.score(last).reshape([rows, self.vocabulary()])
    }

    /// Tokens the model scores over.
    #[must_use]
    pub fn vocabulary(&self) -> usize {
        self.head.as_ref().map_or_else(
            || self.embedding.weight.dims()[0],
            |head| head.weight.dims()[1],
        )
    }

    /// The scores themselves, against a matrix of the model's own or against
    /// the embedding read the other way round.
    ///
    /// Widened before it is turned, not after: `[vocabulary, stream]` is
    /// contiguous, so growing it a dimension costs a stride, where turning it
    /// first leaves a layout the widening cannot describe — and a backend
    /// that cannot describe one copies the whole embedding instead, on every
    /// token. Which would be the second copy of it that having no head at all
    /// is here to avoid.
    fn score(&self, hidden: Tensor<3>) -> Tensor<3> {
        match &self.head {
            Some(head) => head.forward(hidden),
            None => hidden.matmul(self.embedding.weight.val().unsqueeze::<3>().transpose()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::test_checkpoint::small_translator;
    use crate::tts::test_support::assert_close;

    /// The shared shape, one block deeper so that stepping is checked
    /// through more than a single cache.
    fn config(tied: bool) -> TranslatorConfig {
        TranslatorConfig {
            num_hidden_layers: 2,
            ..small_translator(tied)
        }
    }

    fn tokens(rows: &[&[u32]], device: &Device) -> Tensor<2, Int> {
        let flat: Vec<i32> = rows
            .iter()
            .flat_map(|row| row.iter().map(|&token| token as i32))
            .collect();

        Tensor::<1, Int>::from_ints(flat.as_slice(), device).reshape([rows.len(), rows[0].len()])
    }

    #[test]
    fn one_score_per_token_of_the_vocabulary_per_row() {
        let device = Device::flex();
        let config = config(true);
        let model = config.init(&device);
        let mut state = config.stack().state(64, &device);

        let scores = model.forward(tokens(&[&[1, 2, 3], &[4, 5, 6]], &device), &mut state);

        assert_eq!(scores.dims(), [2, config.vocab_size]);
        assert!(scores.into_data().iter::<f32>().all(f32::is_finite));
    }

    /// Stepping a sequence one position at a time reaches what running it
    /// whole does, which is what makes the cache an optimisation rather than
    /// a second model.
    #[test]
    fn stepping_a_sequence_matches_running_it_whole() {
        let device = Device::flex();
        let config = config(true);
        let model = config.init(&device);

        let mut whole = config.stack().state(64, &device);
        let at_once = model.forward(tokens(&[&[1, 2, 3, 4]], &device), &mut whole);

        let mut stepped = config.stack().state(64, &device);
        let mut last = None;
        for token in [1, 2, 3, 4] {
            last = Some(model.forward(tokens(&[&[token]], &device), &mut stepped));
        }

        assert_close(at_once, last.expect("a step"), 1e-4);
    }

    /// A tied model has no head to fill, and scores by reading the embedding
    /// the other way round.
    #[test]
    fn a_tied_model_scores_against_its_own_embedding() {
        let device = Device::flex();
        let tied = config(true).init(&device);
        let untied = config(false).init(&device);

        assert!(tied.head.is_none());
        assert!(untied.head.is_some());
        assert_eq!(tied.vocabulary(), untied.vocabulary());
    }
}

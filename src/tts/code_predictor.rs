//! The code predictor: the residual codebook groups the talker does not
//! predict.
//!
//! Each frame carries several codec groups. The talker predicts the first;
//! this small decoder walks the rest, conditioned on the talker's hidden
//! state and on every group it has already chosen for that frame. Its other
//! product is the summed embedding of the whole frame, which is what the
//! talker consumes as its next input.

use burn::nn::{Embedding, EmbeddingConfig, Linear, LinearConfig, RmsNorm, RmsNormConfig};
use burn::prelude::*;

use crate::tts::attention::AttentionConfig;
use crate::tts::config::CodePredictorConfig;
use crate::tts::decoder::{DecoderConfig, DecoderStack, StackConfig, StackState};
use crate::tts::sampling::Filters;

impl CodePredictorConfig {
    /// The shape of the predictor's decoder stack.
    ///
    /// It addresses one position per group: two for the prefill, then one per
    /// group it walks.
    #[must_use]
    pub const fn stack(&self) -> StackConfig {
        StackConfig {
            block: DecoderConfig {
                attention: AttentionConfig {
                    hidden_size: self.hidden_size,
                    num_heads: self.num_attention_heads,
                    num_key_value_heads: self.num_key_value_heads,
                    head_dim: self.head_dim,
                    rms_norm_eps: self.rms_norm_eps,
                    qk_norm: true,
                },
                intermediate_size: self.intermediate_size,
                layer_scale: false,
            },
            num_layers: self.num_hidden_layers,
            rope_theta: self.rope_theta,
            sliding_window: None,
        }
    }

    /// Builds the predictor with uninitialised weights, for a loader to fill.
    #[must_use]
    pub fn init(&self, device: &Device) -> CodePredictor {
        let groups = self.predicted_groups();
        CodePredictor {
            group_embeddings: (0..groups)
                .map(|_| EmbeddingConfig::new(self.vocab_size, self.hidden_size).init(device))
                .collect(),
            stack: self.stack().init(device),
            output_norm: RmsNormConfig::new(self.hidden_size)
                .with_epsilon(self.rms_norm_eps)
                .init(device),
            group_heads: (0..groups)
                .map(|_| {
                    LinearConfig::new(self.hidden_size, self.vocab_size)
                        .with_bias(false)
                        .init(device)
                })
                .collect(),
        }
    }
}

/// One frame's residual groups, and what the talker reads next.
#[derive(Debug, Clone)]
pub struct PredictedGroups {
    /// Every group of the frame summed into one embedding, the talker's input
    /// for its next step.
    pub embedding: Tensor<3>,
    /// The groups the predictor chose, shaped `(1, groups)`, left on the
    /// device: reading them back is the caller's choice.
    pub tokens: Tensor<2, Int>,
}

/// The code predictor.
#[derive(Module, Debug)]
pub struct CodePredictor {
    group_embeddings: Vec<Embedding>,
    stack: DecoderStack,
    output_norm: RmsNorm,
    group_heads: Vec<Linear>,
}

impl CodePredictor {
    /// Walks every remaining group of one frame, drawing each as `filters`
    /// says.
    ///
    /// `talker_hidden` is the talker's normalised state at the frame, and
    /// `group_zero` the talker's embedding of the group it already chose,
    /// both shaped `(1, 1, hidden)`. `state` is scratch: whatever it held is
    /// forgotten, because groups condition only on their own frame.
    #[must_use]
    pub fn predict(
        &self,
        talker_hidden: Tensor<3>,
        group_zero: Tensor<3>,
        filters: Filters,
        state: &mut StackState,
    ) -> PredictedGroups {
        state.clear();

        let prefill = Tensor::cat(vec![talker_hidden, group_zero.clone()], 1);
        let mut hidden = self.run(prefill, state).narrow(1, 1, 1);

        let mut summed = group_zero;
        let mut tokens = Vec::with_capacity(self.group_heads.len());

        for (group, head) in self.group_heads.iter().enumerate() {
            let scores = head.forward(hidden);
            let [rows, _, vocab] = scores.dims();
            let token = filters.draw(scores.reshape([rows, vocab]));
            let embedded = self.group_embeddings[group].forward(token.clone());

            summed = summed.add(embedded.clone());
            tokens.push(token);

            if group + 1 == self.group_heads.len() {
                break;
            }
            hidden = self.run(embedded, state);
        }

        PredictedGroups {
            embedding: summed,
            tokens: Tensor::cat(tokens, 1),
        }
    }

    fn run(&self, x: Tensor<3>, state: &mut StackState) -> Tensor<3> {
        self.output_norm.forward(self.stack.forward(x, state))
    }

    /// Groups the predictor completes.
    #[must_use]
    #[cfg(test)]
    pub const fn groups(&self) -> usize {
        self.group_heads.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::config::ModelConfig;
    use crate::tts::fixture::shrink_code_predictor;

    const CONFIG_0B6: &[u8] = include_bytes!("../../tests/fixtures/config-0b6.json");

    fn small() -> CodePredictorConfig {
        let mut config = ModelConfig::from_json_bytes(CONFIG_0B6)
            .expect("valid config")
            .talker
            .code_predictor;
        shrink_code_predictor(&mut config);
        config.vocab_size = 32;
        config.num_code_groups = 4;
        config
    }

    fn frame() -> (Tensor<3>, Tensor<3>) {
        let device = Device::flex();
        (
            Tensor::from_floats([[[0.1, -0.2, 0.3, 0.4, -0.5, 0.6, 0.7, -0.8]]], &device),
            Tensor::from_floats([[[0.2; 8]]], &device),
        )
    }

    #[test]
    fn a_frame_yields_one_token_per_remaining_group() {
        let device = Device::flex();
        let config = small();
        let predictor = config.init(&device);
        let mut state = config.stack().state(config.num_code_groups, &device);
        let (talker_hidden, group_zero) = frame();

        let predicted = predictor.predict(talker_hidden, group_zero, Filters::greedy(), &mut state);

        assert_eq!(predicted.tokens.dims(), [1, 3]);
        assert_eq!(predicted.embedding.dims(), [1, 1, config.hidden_size]);
    }

    /// However a group is chosen, it has to name an entry the codebook holds:
    /// one narrowed to nothing would index past the end of it.
    fn assert_groups_land_inside_the_codebook(filters: Filters, attempts: usize) {
        let device = Device::flex();
        let config = small();
        let predictor = config.init(&device);
        let mut state = config.stack().state(config.num_code_groups, &device);

        for _ in 0..attempts {
            let (talker_hidden, group_zero) = frame();
            let predicted = predictor.predict(talker_hidden, group_zero, filters, &mut state);

            assert_eq!(predicted.tokens.dims(), [1, 3]);
            let tokens = predicted.tokens.into_data();
            for token in tokens.as_slice::<i32>().expect("int data") {
                assert!(
                    (0..config.vocab_size as i32).contains(token),
                    "{token} is outside a {}-entry codebook",
                    config.vocab_size
                );
            }
        }
    }

    #[test]
    fn every_group_lands_inside_its_codebook() {
        assert_groups_land_inside_the_codebook(Filters::greedy(), 1);
    }

    #[test]
    fn a_drawn_group_lands_inside_its_codebook_too() {
        let filters = Filters {
            temperature: 1.0,
            top_k: 8,
            top_p: 0.8,
        };
        assert_groups_land_inside_the_codebook(filters, 16);
    }

    /// The predictor conditions on its own frame only. A state carrying an
    /// earlier frame must not change what this one predicts.
    #[test]
    fn a_frame_does_not_depend_on_the_frame_before_it() {
        let device = Device::flex();
        let config = small();
        let predictor = config.init(&device);
        let (talker_hidden, group_zero) = frame();

        let mut fresh = config.stack().state(config.num_code_groups, &device);
        let first = predictor.predict(
            talker_hidden.clone(),
            group_zero.clone(),
            Filters::greedy(),
            &mut fresh,
        );

        let mut reused = config.stack().state(config.num_code_groups, &device);
        let other = Tensor::<3>::from_floats([[[0.9; 8]]], &device);
        let _ = predictor.predict(other.clone(), other, Filters::greedy(), &mut reused);
        let second = predictor.predict(talker_hidden, group_zero, Filters::greedy(), &mut reused);

        assert_eq!(
            first
                .tokens
                .into_data()
                .as_slice::<i32>()
                .expect("int data"),
            second
                .tokens
                .into_data()
                .as_slice::<i32>()
                .expect("int data")
        );
    }
}

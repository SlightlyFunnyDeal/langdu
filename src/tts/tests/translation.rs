//! The Qwen3 text model against the real checkpoints, and against what the
//! reference implementation makes of the same prompts.
//!
//! A group run by its own command, one test at a time: the 1.7B checkpoint
//! widens to some 8GB, which beside another model of its size runs the machine
//! out of memory.

use super::support::{TRANSLATORS, has_translator, load_translator, model_file};
use crate::tts::translator::{TextModel, TranslatorConfig};
use crate::tts::{TranslateOptions, Translator};
use burn::prelude::*;
use serde::Deserialize;

/// One token, so that loading is what is being checked rather than decoding.
fn scores(model: &str) -> Tensor<2> {
    let (config, text, device) = load_translator(model);
    let mut state = config.stack().state(1, &device);
    let tokens = Tensor::<1, Int>::from_ints([config.eos_token_id as i32].as_slice(), &device)
        .reshape([1, 1]);

    text.forward(tokens, &mut state)
}

/// Every parameter filled and every tensor placed, which is what the loader
/// promises and what a rename table quietly rotting would break. The 1.7B
/// says the same thing of a checkpoint that arrives in two files.
#[test]
#[ignore = "needs the downloaded model"]
fn every_fetched_checkpoint_fills_the_model() {
    for model in TRANSLATORS
        .into_iter()
        .filter(|model| has_translator(model))
    {
        let asked = scores(model);

        assert_eq!(asked.dims(), [1, 151_936], "on {model}");
        assert!(
            asked.into_data().iter::<f32>().all(f32::is_finite),
            "on {model}"
        );
    }
}

/// A configuration from one model and weights from another must be an error
/// naming the disagreement, not a model that runs and answers nonsense.
#[test]
#[ignore = "needs the downloaded model"]
fn a_mismatched_configuration_is_an_error() {
    let model = TRANSLATORS[0];
    let device = Device::flex();
    let mut config = TranslatorConfig::from_json_bytes(&model_file(model, "config.json"))
        .expect("readable config");
    config.num_hidden_layers -= 1;

    let error = TextModel::load(
        &config,
        super::support::translator_shards(model),
        &crate::tts::unstopped(),
        &device,
    )
    .expect_err("a 27-layer model cannot hold 28 layers of weights");

    assert!(format!("{error}").contains("unplaced"), "{error}");
}

/// One recorded run of the reference implementation.
#[derive(Debug, Deserialize)]
struct Recorded {
    sentence: String,
    said: String,
    ended: bool,
}

/// The same prompts through `transformers`, greedily continued: recorded once
/// in f32 from the Qwen3-0.6B the manifest pins, so a prompt that changes needs
/// them recorded again.
const REFERENCE: &str = include_str!("../../../tests/fixtures/translation-0b6.json");

/// The port chooses the tokens the reference chose, from the prompt it built
/// itself.
///
/// Greedy on both sides, so agreeing on the answer is agreeing on every
/// score that led to it — and on the prompt, since a template that had
/// drifted would score the first token differently. The template's own text was
/// held to the checkpoint's, byte for byte, as they were recorded.
///
/// The cap is four times what the port would allow, so a row stopping where
/// the reference stopped is the model ending its own turn rather than two
/// runs being cut off at the same place.
#[test]
#[ignore = "needs the downloaded model"]
fn the_port_answers_what_the_reference_answered() {
    let recorded: Vec<Recorded> = serde_json::from_str(REFERENCE).expect("a readable fixture");
    let model = TRANSLATORS[0];
    let translator = Translator::load(
        &model_file(model, "config.json"),
        super::support::translator_shards(model),
        &model_file(model, "tokenizer.json"),
        &crate::tts::unstopped(),
        &Device::flex(),
    )
    .expect("the checkpoint makes a translator");

    for run in &recorded {
        assert!(
            run.ended,
            "the reference was cut off, so this proves nothing"
        );
        let allowed = 4 * (run.said.len() + 1);

        let said = translator
            .translate(
                &run.sentence,
                &TranslateOptions {
                    max_tokens: Some(allowed),
                    ..TranslateOptions::default()
                },
            )
            .expect("the sentence translates");

        assert_eq!(said, run.said, "on {}", run.sentence);
    }
}

//! What the library does against the real 0.6B checkpoint.
//!
//! Every test here needs `langdu fetch` to have run, so every test
//! here is ignored by default. The library reads no files: the fixtures are
//! bytes by the time they reach it, and finding them is this harness's work.

use super::support::{checkpoint, grid, load, load_speech_tokenizer, row};
use crate::tts::sampling::Filters;
use crate::tts::{ModelConfig, Narrowing, Qwen3Tts};
use burn::prelude::*;

fn assert_all_finite<const D: usize>(tensor: &Tensor<D>, what: &str) {
    let read = tensor.clone().into_data();
    let values = read.as_slice::<f32>().expect("f32 data");
    if let Some(index) = values.iter().position(|value| !value.is_finite()) {
        panic!("{what} is {} at element {index}", values[index]);
    }
}

/// Loading is the strictest structural check there is: every one of the
/// checkpoint's tensors must find a parameter of matching shape, and every
/// parameter must be filled. A rename that missed, a projection left
/// untransposed, or a dimension read from the wrong field all fail here.
#[test]
#[ignore = "needs the downloaded model"]
fn the_checkpoint_fills_the_model_exactly() {
    let (config, model, _) = load();

    assert_eq!(model.talker.depth(), config.talker.num_hidden_layers);
    assert_eq!(
        model.code_predictor.groups(),
        config.talker.num_code_groups - 1
    );
}

/// A configuration from one model and weights from another must be an error
/// naming the disagreement, not a model that runs and speaks nonsense.
#[test]
#[ignore = "needs the downloaded model"]
fn a_mismatched_configuration_is_an_error() {
    let device = Device::flex();
    let mut config =
        ModelConfig::from_json_bytes(&checkpoint("config.json")).expect("readable config");
    config.talker.num_hidden_layers -= 1;

    let error = Qwen3Tts::load(
        &config,
        checkpoint("model.safetensors"),
        Narrowing::Kept,
        &crate::tts::unstopped(),
        &device,
    )
    .expect_err("a 27-layer model cannot hold 28 layers of weights");

    assert!(format!("{error}").contains("unplaced"), "{error}");
}

#[test]
#[ignore = "needs the downloaded model"]
fn the_talker_scores_a_real_prompt() {
    let (config, model, device) = load();
    let talker = &config.talker;

    let prompt = [
        talker.codec_think_id,
        talker.codec_think_bos_id,
        talker
            .language_id("chinese")
            .expect("a Mandarin checkpoint"),
        talker.codec_think_eos_id,
        talker
            .speaker_id("vivian")
            .expect("a checkpoint with vivian"),
        talker.codec_bos_id,
    ];
    let mut state = talker.stack().state(prompt.len(), &device);
    let prompt = row(&prompt, &device);

    let hidden = model
        .talker
        .forward(model.talker.embed_codec(prompt), &mut state);
    let logits = model.talker.logits(hidden.clone());

    assert_eq!(hidden.dims(), [1, 6, talker.hidden_size]);
    assert_eq!(logits.dims(), [1, 6, talker.vocab_size]);
    assert_eq!(state.len(), 6);
    assert_all_finite(&hidden, "a hidden state");
    assert_all_finite(&logits, "a logit");
}

/// Both channels must reach the same width by different routes: text through
/// a wider embedding and a projection, codec straight in.
#[test]
#[ignore = "needs the downloaded model"]
fn both_channels_embed_into_one_stream() {
    let (config, model, device) = load();
    let tokens = row(&[1, 2, 3], &device);

    let text = model.talker.embed_text(tokens.clone());
    let codec = model.talker.embed_codec(tokens);

    assert_eq!(text.dims(), [1, 3, config.talker.hidden_size]);
    assert_eq!(codec.dims(), [1, 3, config.talker.hidden_size]);
    assert_all_finite(&text, "a text embedding");
    assert_all_finite(&codec, "a codec embedding");
}

#[test]
#[ignore = "needs the downloaded model"]
fn the_code_predictor_completes_a_real_frame() {
    let (config, model, device) = load();
    let talker = &config.talker;
    let mut talker_state = talker.stack().state(1, &device);
    let mut predictor_state = talker
        .code_predictor
        .stack()
        .state(talker.code_predictor.num_code_groups, &device);

    let frame = row(&[talker.codec_bos_id], &device);
    let group_zero = model.talker.embed_codec(frame);
    let hidden = model.talker.forward(group_zero.clone(), &mut talker_state);

    let predicted =
        model
            .code_predictor
            .predict(hidden, group_zero, Filters::greedy(), &mut predictor_state);

    assert_eq!(predicted.tokens.dims(), [1, talker.num_code_groups - 1]);
    assert_eq!(predicted.embedding.dims(), [1, 1, talker.hidden_size]);
    assert_all_finite(&predicted.embedding, "a frame embedding");

    let vocab = i32::try_from(talker.code_predictor.vocab_size).expect("a vocabulary that fits");
    let tokens = predicted.tokens.into_data();
    for token in tokens.as_slice::<i32>().expect("int data") {
        assert!(
            (0..vocab).contains(token),
            "{token} is outside the codebook"
        );
    }
}

/// The same structural check for the second checkpoint, which is where the
/// speech tokenizer's rename table is proved: its decoder half must fill
/// exactly, and its encoder half must be the only thing left over.
#[test]
#[ignore = "needs the downloaded model"]
fn the_speech_tokenizer_fills_its_decoder_exactly() {
    let (config, tokenizer, device) = load_speech_tokenizer();

    let frames = 5;
    let groups = config.decoder.num_quantizers;
    let tokens: Vec<u32> = (0..groups * frames)
        .map(|index| (index * 37 % config.decoder.codebook_size) as u32)
        .collect();

    let samples = tokenizer.decode(grid(&tokens, groups, &device));

    assert_eq!(samples.dims(), [frames * config.decode_upsample_rate]);
    assert_all_finite(&samples, "the decoded waveform");
}

/// A waveform whose every sample sits at the bound would be a clipped one, and
/// a silent decode would pass every finiteness check there is.
#[test]
#[ignore = "needs the downloaded model"]
fn the_speech_tokenizer_speaks_rather_than_clipping_or_falling_silent() {
    let (config, tokenizer, device) = load_speech_tokenizer();

    let groups = config.decoder.num_quantizers;
    let tokens: Vec<u32> = (0..groups * 8)
        .map(|index| (index * 101 % config.decoder.codebook_size) as u32)
        .collect();

    let samples = tokenizer.decode(grid(&tokens, groups, &device)).into_data();
    let samples = samples.as_slice::<f32>().expect("f32 data");

    let loudest = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    assert!(loudest > 1e-4, "the decode was silent");
    assert!(
        samples.iter().filter(|s| s.abs() >= 1.0).count() * 2 < samples.len(),
        "most of the decode is clipped"
    );
}

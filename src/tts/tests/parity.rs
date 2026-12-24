//! The port against the implementation it was ported from.
//!
//! Every fixture was recorded on the CPU in f32.
//!
//! `tests/fixtures/activations-0b6.safetensors` holds what the reference
//! computes for one fixed pair of token sequences, with nothing sampled. Every
//! tensor from the language model is compared against it, so a difference in
//! any layer surfaces as a difference in the tensor that layer feeds — not,
//! three stages later, as a wrong-sounding voice. That layer-by-layer split is
//! what the speech tokenizer's fixture does not need: decoding is one
//! deterministic pass, so agreeing on the samples is agreeing throughout.
//!
//! The fixtures were recorded once and are kept as they are: the reference
//! that wrote them is not part of this project, so they are not regenerated.

use super::support::{floats, grid, load, load_speech_tokenizer, read_tokens, row, write_wav};
use crate::tts::prompt::Prompt;
use crate::tts::sampling::Filters;
use crate::tts::tokenizer::TextTokenizer;
use crate::tts::{ModelConfig, Qwen3Tts, Sampling, SpeechOptions};
use burn::prelude::*;
use safetensors::SafeTensors;

const FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/activations-0b6.safetensors");

/// What the reference and the port must agree within across the talker.
///
/// The two sum in different orders on different kernels, so exact equality is
/// not on offer. The worst element measured is 3.2e-4, on an activation of
/// magnitude 33 — around 1e-5 relative, which is what f32 accumulated over 28
/// layers costs. This leaves that a threefold margin and still fails anything
/// structural, every one of which moved an element by more than a tenth.
const TOLERANCE: f32 = 1e-3;

/// The same, for samples, which are bounded to `[-1, 1]` rather than free to
/// grow layer by layer. The worst element measured is 9.6e-7 on a sample of
/// magnitude 0.11, so this leaves a tenfold margin.
const WAVEFORM_TOLERANCE: f32 = 1e-5;

fn shaped(fixture: &SafeTensors, name: &str) -> (Vec<f32>, Vec<usize>) {
    let view = fixture.tensor(name).expect("a recorded tensor");
    (floats(fixture, name), view.shape().to_vec())
}

fn tokens(fixture: &SafeTensors, name: &str) -> Vec<u32> {
    let view = fixture.tensor(name).expect("a recorded tensor");
    view.data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| u32::from_le_bytes(*bytes))
        .collect()
}

/// Compares against the recorded tensor, reporting the worst element and
/// where it sits rather than the first that trips.
fn assert_matches_reference<const D: usize>(
    actual: Tensor<D>,
    fixture: &SafeTensors,
    name: &str,
    tolerance: f32,
) {
    let (expected, shape) = shaped(fixture, name);
    assert_eq!(actual.dims().to_vec(), shape, "{name} has the wrong shape");

    let read = actual.into_data();
    let actual = read.as_slice::<f32>().expect("f32 data");

    let (worst, difference) = actual
        .iter()
        .zip(&expected)
        .map(|(left, right)| (left - right).abs())
        .enumerate()
        .max_by(|left, right| left.1.total_cmp(&right.1))
        .expect("a non-empty tensor");

    assert!(
        difference <= tolerance,
        "{name} differs by {difference} at element {worst}: {} against {}",
        actual[worst],
        expected[worst]
    );
}

struct Reference {
    fixture: SafeTensors<'static>,
    config: ModelConfig,
    model: Qwen3Tts,
    device: Device,
}

fn reference() -> Reference {
    let (config, model, device) = load();
    Reference {
        fixture: SafeTensors::deserialize(FIXTURE).expect("a readable fixture"),
        config,
        model,
        device,
    }
}

#[test]
#[ignore = "needs the downloaded model"]
fn both_embeddings_match_the_reference() {
    let it = reference();

    let codec = row(&tokens(&it.fixture, "input_codec_tokens"), &it.device);
    let text = row(&tokens(&it.fixture, "input_text_tokens"), &it.device);

    assert_matches_reference(
        it.model.talker.embed_codec(codec),
        &it.fixture,
        "codec_embedding",
        TOLERANCE,
    );
    assert_matches_reference(
        it.model.talker.embed_text(text),
        &it.fixture,
        "text_embedding",
        TOLERANCE,
    );
}

/// Twenty-eight blocks of attention, rotation, normalisation and gating, in
/// one comparison. Whatever this catches, it catches before generation exists
/// to obscure it.
#[test]
#[ignore = "needs the downloaded model"]
fn the_talker_matches_the_reference() {
    let it = reference();
    let read = tokens(&it.fixture, "input_codec_tokens");
    let mut state = it.config.talker.stack().state(read.len(), &it.device);

    let codec = row(&read, &it.device);
    let hidden = it
        .model
        .talker
        .forward(it.model.talker.embed_codec(codec), &mut state);
    let logits = it.model.talker.logits(hidden.clone());

    assert_matches_reference(hidden, &it.fixture, "talker_hidden", TOLERANCE);
    assert_matches_reference(logits, &it.fixture, "talker_logits", TOLERANCE);
}

#[test]
#[ignore = "needs the downloaded model"]
fn the_code_predictor_matches_the_reference() {
    let it = reference();
    let talker = &it.config.talker;
    let read = tokens(&it.fixture, "input_codec_tokens");
    let mut talker_state = talker.stack().state(read.len(), &it.device);
    let mut predictor_state = talker
        .code_predictor
        .stack()
        .state(talker.code_predictor.num_code_groups, &it.device);

    let codec = row(&read, &it.device);
    let embedded = it.model.talker.embed_codec(codec);
    let hidden = it.model.talker.forward(embedded.clone(), &mut talker_state);

    let last = hidden.dims()[1] - 1;
    let predicted = it.model.code_predictor.predict(
        hidden.narrow(1, last, 1),
        embedded.narrow(1, last, 1),
        Filters::greedy(),
        &mut predictor_state,
    );

    assert_matches_reference(
        predicted.embedding,
        &it.fixture,
        "code_predictor_embedding",
        TOLERANCE,
    );

    assert_eq!(
        read_tokens(predicted.tokens),
        tokens(&it.fixture, "code_predictor_tokens")
    );
}

/// The speech tokenizer's own fixture: one real sentence's codec tokens, and
/// what the reference decodes them into.
const TOKENIZER_FIXTURE: &[u8] =
    include_bytes!("../../../tests/fixtures/activations-tokenizer.safetensors");

/// Decoding is deterministic, so the whole of it is one comparison: a stage
/// that disagreed anywhere could not arrive at the same samples.
///
/// The decode is also written to `target/parity.wav`, because agreeing with
/// the reference to six decimal places and being speech are different claims,
/// and only one of them can be asserted.
#[test]
#[ignore = "needs the downloaded model"]
fn the_speech_tokenizer_matches_the_reference() {
    let fixture = SafeTensors::deserialize(TOKENIZER_FIXTURE).expect("a readable fixture");
    let (config, tokenizer, device) = load_speech_tokenizer();

    let recorded = tokens(&fixture, "codec_tokens");
    let groups = config.decoder.num_quantizers;
    let samples = tokenizer.decode(grid(&recorded, groups, &device));

    assert_eq!(
        samples.dims(),
        [recorded.len() / groups * config.decode_upsample_rate]
    );
    let read = samples.clone().into_data();
    let wav = write_wav(
        "parity.wav",
        read.as_slice::<f32>().expect("f32 data"),
        config.output_sample_rate,
    );
    println!("wrote {}", wav.display());

    // The fixture keeps only the sentence's last frames, so that a recording
    // taken well past the decoder's attention window still fits here.
    let kept = shaped(&fixture, "waveform").1[0];
    let tail = samples.narrow(0, read.num_elements() - kept, kept);
    assert_matches_reference(tail, &fixture, "waveform", WAVEFORM_TOLERANCE);
}

/// The generation loop's own fixture: one sentence run with nothing sampled
/// anywhere, so that the tokens themselves can be compared and not only the
/// sound of them.
const GENERATION_FIXTURE: &[u8] =
    include_bytes!("../../../tests/fixtures/activations-generation.safetensors");

/// The sentence the fixture was recorded for, and the voice it was read in.
const GENERATION_SENTENCE: &str = "今天天氣很好。";
const GENERATION_SPEAKER: &str = "vivian";
const GENERATION_LANGUAGE: &str = "chinese";

fn greedily() -> SpeechOptions {
    SpeechOptions {
        speaker: Some(GENERATION_SPEAKER.to_string()),
        language: Some(GENERATION_LANGUAGE.to_string()),
        sampling: Sampling {
            max_frames: 256,
            ..Sampling::greedy()
        },
    }
}

/// The prompt is where a port goes wrong quietly: a control token in the wrong
/// place still embeds, still runs, and still produces sound. Comparing the two
/// channels catches the layout, and comparing what they sum to catches the
/// embedding.
#[test]
#[ignore = "needs the downloaded model"]
fn the_prompt_matches_the_reference() {
    let fixture = SafeTensors::deserialize(GENERATION_FIXTURE).expect("a readable fixture");
    let (config, model, device) = load();
    let tokenizer = TextTokenizer::from_json_bytes(&super::support::checkpoint("tokenizer.json"))
        .expect("a tokenizer");

    let sentence = tokenizer
        .encode_prompt(GENERATION_SENTENCE)
        .expect("it encodes");
    let prompt = Prompt::build(
        &config,
        &sentence,
        config.talker.speaker_id(GENERATION_SPEAKER),
        config.talker.language_id(GENERATION_LANGUAGE),
    );

    assert_eq!(prompt.text, tokens(&fixture, "prompt_text_ids"));
    assert_eq!(prompt.codec, tokens(&fixture, "prompt_codec_ids"));
    assert_eq!(
        prompt.carries_codec,
        floats(&fixture, "prompt_codec_mask")
            .iter()
            .map(|carries| *carries > 0.5)
            .collect::<Vec<bool>>()
    );

    assert_matches_reference(
        prompt.embed(&model.talker, &device),
        &fixture,
        "prompt_embeddings",
        TOLERANCE,
    );
}

/// Nothing is sampled on either side, so the two must choose the same tokens —
/// every group of every frame, and the same number of frames before the talker
/// ends the utterance.
///
/// This is the strictest claim the port makes. A single element of a logit
/// landing the wrong side of a tie would send the rest of the utterance
/// somewhere else entirely, so agreement here is agreement about the whole
/// loop: the prompt, the cache, the suppression, the penalty, the feedback
/// between the two models, and where it stops.
#[test]
#[ignore = "needs the downloaded model"]
fn a_greedy_run_chooses_the_tokens_the_reference_chose() {
    let fixture = SafeTensors::deserialize(GENERATION_FIXTURE).expect("a readable fixture");
    let voice = super::support::load_voice();

    let grid = voice
        .generate(GENERATION_SENTENCE, &greedily())
        .expect("it speaks");

    let expected = tokens(&fixture, "codec_tokens");
    let [groups, frames] = grid.dims();
    let actual = read_tokens(grid);

    let divergence = actual
        .iter()
        .zip(&expected)
        .position(|(left, right)| left != right);
    assert!(
        divergence.is_none() && actual.len() == expected.len(),
        "{groups} groups of {frames} frames against {} tokens, first differing at {divergence:?}",
        expected.len(),
    );
}

/// Agreeing with a recording is not the same as sounding like speech, and the
/// sampled path has no recording to agree with at all. This runs it as a
/// frontend would and asserts what can be asserted — that the audio is finite,
/// bounded, long enough to be the sentence, and not silence — then writes it
/// out for the only check that settles the rest.
#[test]
#[ignore = "needs the downloaded model"]
fn a_sampled_run_produces_speech() {
    let voice = super::support::load_voice();
    let options = SpeechOptions {
        sampling: Sampling {
            max_frames: 256,
            seed: Some(7),
            ..Sampling::default()
        },
        ..greedily()
    };

    let audio = voice.say(GENERATION_SENTENCE, &options).expect("it speaks");

    let read = audio.into_data();
    let samples = read.as_slice::<f32>().expect("f32 data");
    let wav = write_wav("say.wav", samples, voice.sample_rate());
    println!("wrote {}", wav.display());

    assert!(
        samples.iter().all(|sample| sample.is_finite()),
        "the audio is not finite throughout"
    );
    let peak = samples
        .iter()
        .fold(0.0_f32, |loudest, sample| loudest.max(sample.abs()));
    assert!(
        (0.05..=1.0).contains(&peak),
        "a peak of {peak} is silence or clipping rather than speech"
    );

    let seconds = samples.len() as f32 / voice.sample_rate() as f32;
    assert!(
        (0.5..30.0).contains(&seconds),
        "{seconds} seconds is not a reading of a seven-character sentence"
    );
}

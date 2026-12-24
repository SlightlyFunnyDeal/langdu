//! `PrimeTTS` against the export its weights were taken from.
//!
//! `tests/fixtures/activations-primetts.safetensors` holds what onnxruntime
//! computes at each stage of the ONNX export, the export's one random draw
//! pinned, for two utterances. The short one is kept whole, so each stage
//! is given the export's own inputs and a difference surfaces in the stage
//! that made it. The long one, long enough for the attention to look past
//! its window of distances, is said from its symbols to its samples by
//! every speaker, and held to the stretches that were kept.
//!
//! It was recorded from `v21_mbistft_16k/primetts_v21_3voice.onnx` at commit
//! `7c47a46121d7006b2fc3cf7c49349fe5a86a9c5d` of
//! <https://huggingface.co/Luigi/PrimeTTS>.

use super::support::{apart, floats, integers, model_file, recorded};
use crate::tts::primetts::{Phones, Prior};
use crate::tts::{PrimeTts, PrimeTtsFiles};
use burn::prelude::*;
use safetensors::SafeTensors;

const FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/activations-primetts.safetensors");

/// The directory `langdu fetch primetts` writes the voice to.
const MODEL: &str = "primetts-v2_1";

/// The speaker the short utterance was recorded from.
const SHORT_SPEAKER: usize = 0;
const SPEAKERS: usize = 3;

/// The pace the checkpoint was trained to speak at, which is the export's.
const AS_TRAINED: f32 = 1.0;

/// Radians the recording's noise turns through each draw.
const NOISE_STEP: f64 = 0.37;

/// Samples the voice speaks for each frame.
const SAMPLES_A_FRAME: usize = 256;

/// The most symbols the voice is given at once.
const REACH: usize = 400;

/// How far a stage may sit from the export's, as the root mean square of
/// the difference over that of the stage itself.
///
/// The two sum in different orders on different kernels, which costs the
/// worst stage measured, the short utterance's samples, 3.9e-6. The nearest
/// wrong network tried, the encoder's norms with an epsilon of 1e-12 for
/// 1e-5, leaves the short utterance's mean at 5.0e-5.
const TOLERANCE: f32 = 2e-5;

/// The same for the long utterance's samples, which every stage before
/// them has been through: 5.2e-5 at the worst of three speakers, where that
/// wrong network sits at 6.6e-4 for its best.
const SPOKEN_TOLERANCE: f32 = 5e-4;

/// The rule files, in the order a text is put through them.
const RULES: [&str; 2] = ["date-zh.fst", "number-zh.fst"];

fn prime(device: &Device) -> PrimeTts {
    let rules = RULES.map(|name| model_file(MODEL, name));
    let files = PrimeTtsFiles {
        config: &model_file(MODEL, "config.json"),
        weights: model_file(MODEL, "model.safetensors"),
        symbols: &model_file(MODEL, "symbol_table.json"),
        lexicon: &model_file(MODEL, "lexicon.json"),
        english: &model_file(MODEL, "cmudict.dict"),
        rules: &rules.each_ref().map(Vec::as_slice),
    };
    PrimeTts::load(files, device).expect("the fetched voice")
}

/// What the export was fed for its one draw.
fn pinned_noise() -> impl FnMut() -> f64 {
    let mut drawn = 0.0;
    move || {
        drawn += 1.0;
        (NOISE_STEP * drawn).sin()
    }
}

fn assert_matches_reference<const D: usize>(actual: Tensor<D>, fixture: &SafeTensors, name: &str) {
    let read = actual.into_data();
    let actual = read.as_slice::<f32>().expect("f32 data");
    let relative = apart(actual, &floats(fixture, name), name);
    assert!(
        relative <= TOLERANCE,
        "{name} is {relative} from the export's, relative to its size"
    );
}

/// Holds a stretch of the long utterance's samples to the export's.
fn assert_spoken(actual: &[f32], fixture: &SafeTensors, name: &str) {
    let relative = apart(actual, &floats(fixture, name), name);
    assert!(
        relative <= SPOKEN_TOLERANCE,
        "{name} is {relative} from the export's, relative to its size"
    );
}

/// The rows an utterance was recorded from: symbols, tones, languages.
fn rows(fixture: &SafeTensors, utterance: &str) -> [Vec<u32>; 3] {
    ["x", "tone", "lang"].map(|name| {
        integers(fixture, &format!("{utterance}.{name}"))
            .into_iter()
            .map(|row| u32::try_from(row).expect("a row"))
            .collect()
    })
}

fn frames(fixture: &SafeTensors, name: &str) -> Vec<usize> {
    integers(fixture, name)
        .into_iter()
        .map(|frames| usize::try_from(frames).expect("a count of frames"))
        .collect()
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn the_prior_matches_the_export() {
    let fixture = SafeTensors::deserialize(FIXTURE).expect("a readable fixture");
    let prime = prime(&Device::flex());

    for (utterance, speakers) in [("short", SHORT_SPEAKER..=SHORT_SPEAKER), ("long", 0..=2)] {
        let [ids, tones, languages] = rows(&fixture, utterance);
        let phones = Phones {
            ids: &ids,
            tones: &tones,
            languages: &languages,
        };
        for speaker in speakers {
            let prior = prime.prior(&phones, speaker, AS_TRAINED).expect("a prior");
            let lasting = if utterance == "short" {
                "short.durations".to_owned()
            } else {
                format!("long.durations.{speaker}")
            };
            assert_eq!(prior.durations, frames(&fixture, &lasting), "{lasting}");
            assert_matches_reference(prior.mean, &fixture, &format!("{utterance}.mean"));
            assert_matches_reference(prior.log_scale, &fixture, &format!("{utterance}.log_scale"));
        }
    }
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn the_flow_and_the_decoder_match_the_export() {
    let fixture = SafeTensors::deserialize(FIXTURE).expect("a readable fixture");
    let device = Device::flex();
    let prime = prime(&device);
    let prior = Prior {
        mean: recorded(&fixture, "short.mean", &device),
        log_scale: recorded(&fixture, "short.log_scale", &device),
        durations: frames(&fixture, "short.durations"),
    };

    let latent = prime
        .latent(&prior, SHORT_SPEAKER, pinned_noise())
        .expect("a latent");
    let spectrum = prime.spectrum(recorded(&fixture, "short.latent", &device));
    let samples = prime.speak(recorded(&fixture, "short.last_conv", &device));

    assert_matches_reference(latent, &fixture, "short.latent");
    assert_matches_reference(spectrum, &fixture, "short.last_conv");
    assert_matches_reference(samples, &fixture, "short.samples");
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn a_long_utterance_matches_the_export_from_its_symbols_to_its_samples() {
    let fixture = SafeTensors::deserialize(FIXTURE).expect("a readable fixture");
    let prime = prime(&Device::flex());
    let [ids, tones, languages] = rows(&fixture, "long");
    let phones = Phones {
        ids: &ids,
        tones: &tones,
        languages: &languages,
    };

    for speaker in 0..SPEAKERS {
        let prior = prime.prior(&phones, speaker, AS_TRAINED).expect("a prior");
        let latent = prime
            .latent(&prior, speaker, pinned_noise())
            .expect("a latent");
        let [_, width, frames] = latent.dims();
        let kept = fixture
            .tensor(&format!("long.latent.{speaker}"))
            .expect("a recorded tensor")
            .shape()[1];
        let samples = prime.speak(prime.spectrum(latent.clone())).into_data();
        let samples = samples.as_slice::<f32>().expect("f32 data");
        let (head, tail) = (
            format!("long.head.{speaker}"),
            format!("long.tail.{speaker}"),
        );
        let kept_of = |name: &str| fixture.tensor(name).expect("a recorded tensor").shape()[0];

        assert_eq!(frames, prior.durations.iter().sum::<usize>());
        assert_matches_reference(
            latent.narrow(2, 0, kept).reshape([width, kept]),
            &fixture,
            &format!("long.latent.{speaker}"),
        );
        assert_eq!(samples.len(), frames * SAMPLES_A_FRAME);
        assert_spoken(&samples[..kept_of(&head)], &fixture, &head);
        assert_spoken(&samples[samples.len() - kept_of(&tail)..], &fixture, &tail);
    }
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn a_sentence_is_the_same_samples_twice_and_longer_at_a_slower_pace() {
    let prime = prime(&Device::flex());
    let words = ["今天", "天氣", "很", "好", "，", "我們", "去", "公園", "。"];
    let said = |pace: f32| -> (Vec<f32>, Vec<usize>) {
        let said = prime.say(&words, SHORT_SPEAKER, pace).expect("samples");
        let said = said.expect("words that are voiced");
        let samples = said.samples.into_data();
        (
            samples.as_slice::<f32>().expect("f32 data").to_vec(),
            said.leaves,
        )
    };

    let (once, leaves) = said(AS_TRAINED);

    assert_eq!((once.clone(), leaves.clone()), said(AS_TRAINED));
    assert!(said(0.5).0.len() > once.len());
    assert!(once.iter().any(|sample| sample.abs() > 0.01), "silence");
    assert!(leaves.is_sorted() && leaves[0] > 0, "{leaves:?}");
    assert_eq!(leaves.last(), Some(&once.len()));
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn a_sentence_longer_than_the_voice_says_at_once_is_said_in_pieces() {
    let prime = prime(&Device::flex());
    let clause = ["我們", "今天", "去", "公園", "走走", "，"];
    let words: Vec<&str> = clause
        .iter()
        .cycle()
        .take(clause.len() * 40)
        .copied()
        .collect();
    assert!(prime.spell(&words).ids.len() > 2 * REACH);

    let said = prime
        .say(&words, SHORT_SPEAKER, AS_TRAINED)
        .expect("samples")
        .expect("words that are voiced");

    let [samples] = said.samples.dims();
    assert!(said.leaves.is_sorted());
    assert_eq!(said.leaves.last(), Some(&samples));
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn the_lexicon_as_fetched_reads_what_its_corrections_and_the_rules_cover() {
    let prime = prime(&Device::flex());

    let asked = prime.spell(&["你", "參與", "了", "嗎", "？"]);
    assert_eq!(asked.tones, [3, 3, 1, 1, 4, 5, 5, 5, 5, 0]);
    assert_eq!(asked.ends, [2, 5, 7, 9, 10]);

    let counted = prime.spell(&["一", "天", "，", "第", "一", "天", "，", "不", "去"]);
    assert_eq!(
        counted.tones,
        [4, 1, 1, 1, 0, 4, 4, 1, 1, 1, 1, 0, 2, 2, 4, 4]
    );

    let corrected = prime.spell(&["為", "法國", "教學"]);
    assert_eq!(corrected.tones, [2, 2, 3, 3, 2, 2, 2, 4, 4, 4, 2, 2, 2]);

    let whole = prime.spell(&["地緣政治"]);
    let parts = prime.spell(&["地緣", "政治"]);
    assert_eq!((whole.ids, whole.tones), (parts.ids, parts.tones));

    let written = prime.spell(&["有", "25", "%", "的", "人"]);
    let spelled_out = prime.spell(&["有", "百分之", "二十五", "的", "人"]);
    assert_eq!(written.ids, spelled_out.ids);
    assert_eq!(written.tones, spelled_out.tones);
    assert!(written.unread.is_empty() && written.is_voiced);
    assert_eq!(written.ends[1], written.ends[2]);
}

/// Per cent and per mille signs after numbers in digits and in numerals,
/// each beside its symbols, their tones and each word's end, as `PrimeTTS`
/// spelled them while it read the sign at the sound rather than the text.
const PER_CENT: [(&[&str], &str); 9] = [
    (
        &["漲", "了", "1", ".", "5", "%", "。"],
        "[18, 35, 11, 27, 4, 29, 7, 34, 18, 87, 38, 8, 38, 33, 39, 81] [3, 3, 5, 5, 3, 3, 1, 1, 1, 1, 1, 3, 3, 3, 3, 0] [2, 4, 11, 14, 15, 15, 16]",
    ),
    (
        &["約", "30", "％", "的", "人"],
        "[40, 28, 4, 29, 7, 34, 18, 87, 24, 33, 20, 87, 8, 27, 21, 34] [1, 1, 3, 3, 1, 1, 1, 1, 1, 1, 2, 2, 5, 5, 2, 2] [2, 12, 12, 14, 16]",
    ),
    (
        &["從", "5", "%", "升", "到", "12", ".", "25", "%"],
        "[23, 39, 36, 4, 29, 7, 34, 18, 87, 39, 20, 36, 8, 31, 4, 29, 7, 34, 18, 87, 20, 87, 37, 8, 38, 33, 37, 39] [2, 2, 2, 3, 3, 1, 1, 1, 1, 3, 1, 1, 4, 4, 3, 3, 1, 1, 1, 1, 2, 2, 4, 3, 3, 3, 4, 3] [3, 10, 10, 12, 14, 23, 26, 28, 28]",
    ),
    (
        &["成長", "2", "‰"],
        "[19, 36, 18, 35, 16, 38, 33, 7, 34, 18, 87, 37] [2, 2, 3, 3, 1, 1, 1, 1, 1, 1, 1, 4] [4, 12, 12]",
    ),
    (
        &["有", "1", "%", "的", "機率"],
        "[38, 32, 4, 29, 7, 34, 18, 87, 38, 8, 27, 15, 38, 11, 40] [3, 3, 3, 3, 1, 1, 1, 1, 1, 5, 5, 1, 1, 4, 4] [2, 9, 9, 11, 15]",
    ),
    (
        &["達到", "100", "%", "。"],
        "[8, 25, 8, 31, 4, 29, 7, 34, 18, 87, 38, 4, 29, 81] [2, 2, 4, 4, 3, 3, 1, 1, 1, 1, 4, 3, 3, 0] [4, 13, 13, 14]",
    ),
    (
        &["五十", "%"],
        "[4, 29, 7, 34, 18, 87, 39, 20, 87] [3, 3, 1, 1, 1, 1, 3, 2, 2] [9, 9]",
    ),
    (
        &["百分之", "百"],
        "[4, 29, 7, 34, 18, 87, 4, 29] [3, 3, 1, 1, 1, 1, 3, 3] [6, 8]",
    ),
    (&["好", "%", "！"], "[14, 31, 83] [3, 3, 0] [2, 2, 3]"),
];

/// What a spelling is compared by: its symbols, their tones and where each
/// word ends.
fn spelled(prime: &PrimeTts, words: &[&str]) -> String {
    let spelling = prime.spell(words);
    format!(
        "{:?} {:?} {:?}",
        spelling.ids, spelling.tones, spelling.ends
    )
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn a_per_cent_is_spelled_as_it_was_read_at_the_sound() {
    let prime = prime(&Device::flex());

    for (words, before) in PER_CENT {
        assert_eq!(spelled(&prime, words), before, "for {}", words.concat());
    }
}

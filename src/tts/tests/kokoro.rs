//! Kokoro against the export it was last run from.
//!
//! `tests/fixtures/activations-kokoro.safetensors` holds what onnxruntime
//! computes for one short sentence at each stage of the ONNX export, the
//! export's random draws pinned. A stage is compared where it leaves the
//! network, and each is given the export's own inputs, so a difference
//! surfaces in the stage that made it.
//!
//! It was recorded from the export sherpa-onnx ships, at commit
//! `423bfb9ccd6a66115a76602a9630ffea265ae176` of
//! <https://huggingface.co/csukuangfj/kokoro-multi-lang-v1_1>. The export's
//! inverse STFT is not the textbook one, so `audio` is the textbook inverse
//! over the export's own last convolution.
//!
//! `tests/fixtures/kokoro-rules.tsv` holds texts written in digits beside
//! what sherpa-onnx 2.0.3 made of each with the voice's rule files.

use super::support::{apart, floats, integers, model_file, recorded};
use crate::tts::kokoro::Prosody;
use crate::tts::text::{Rules, Script, spell_out};
use crate::tts::{Kokoro, KokoroFiles};
use burn::prelude::*;
use safetensors::SafeTensors;

const FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/activations-kokoro.safetensors");
const RULED: &str = include_str!("../../../tests/fixtures/kokoro-rules.tsv");

/// The rule files, in the order a text is put through them.
const RULES: [&str; 2] = ["date-zh.fst", "number-zh.fst"];
const LEXICONS: [&str; 2] = ["lexicon-us-en.txt", "lexicon-zh.txt"];

/// The speaker the fixture's style is a row of, `zf_001`, and the sentence
/// its ids are the phonemes of.
const SPEAKER: usize = 3;
const SENTENCE: &str = "你好。";

/// The pace the checkpoint was trained to speak at, which is the export's.
const AS_TRAINED: f32 = 1.0;

/// The directory `langdu fetch kokoro` writes the upstream files to.
const MODEL: &str = "kokoro-v1_1-zh";

/// How far a stage may sit from the export's, as the root mean square of
/// the difference over that of the stage itself.
///
/// The two sum in different orders on different kernels, which costs the
/// worst stage measured, the BERT, 2.6e-6. The nearest wrong network, the
/// BERT with the exact GELU for the approximate one, sits at 1.4e-3.
const TOLERANCE: f32 = 1e-4;

fn assert_matches_reference<const D: usize>(actual: Tensor<D>, fixture: &SafeTensors, name: &str) {
    let read = actual.into_data();
    let actual = read.as_slice::<f32>().expect("f32 data");
    let relative = apart(actual, &floats(fixture, name), name);
    assert!(
        relative <= TOLERANCE,
        "{name} is {relative} from the export's, relative to its size"
    );
}

fn files<const N: usize>(names: [&str; N]) -> [Vec<u8>; N] {
    names.map(|name| model_file(MODEL, name))
}

fn kokoro(device: &Device) -> Kokoro {
    let (lexicons, rules) = (files(LEXICONS), files(RULES));
    let files = KokoroFiles {
        config: &model_file(MODEL, "config.json"),
        weights: model_file(MODEL, "model.safetensors"),
        voices: &model_file(MODEL, "voices.bin"),
        lexicons: &lexicons.each_ref().map(Vec::as_slice),
        rules: &rules.each_ref().map(Vec::as_slice),
    };
    Kokoro::load(files, device).expect("the fetched voice")
}

#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn the_prosody_matches_the_export() {
    let fixture = SafeTensors::deserialize(FIXTURE).expect("a readable fixture");
    let ids: Vec<u32> = integers(&fixture, "ids")
        .into_iter()
        .map(|id| u32::try_from(id).expect("a phoneme id"))
        .collect();
    let kokoro = kokoro(&Device::flex());

    let prosody = kokoro
        .prosody(&ids, &floats(&fixture, "style"), AS_TRAINED)
        .expect("a prosody");

    assert_matches_reference(prosody.encoded, &fixture, "encoded");
    let durations: Vec<i64> = prosody
        .durations
        .iter()
        .map(|&frames| frames as i64)
        .collect();
    assert_eq!(durations, integers(&fixture, "durations"));
    assert_matches_reference(prosody.pitch, &fixture, "pitch");
    assert_matches_reference(prosody.energy, &fixture, "energy");
    assert_matches_reference(prosody.aligned, &fixture, "aligned");
}

/// Radians the recording's pinned noise turns through each sample.
const NOISE_STEP: f32 = 0.37;

/// The sines the excitation mixes: the pitch and its eight harmonics.
const HARMONICS: usize = 9;

/// How far the excitation may sit from the export's.
///
/// The export sums each harmonic's phase in single precision and the port
/// in double, so the two part ways as a sentence goes on: by 8.1e-4 over
/// this one's second.
const EXCITATION_TOLERANCE: f32 = 3e-3;

#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn the_vocoder_matches_the_export() {
    let fixture = SafeTensors::deserialize(FIXTURE).expect("a readable fixture");
    let device = Device::flex();
    let kokoro = kokoro(&device);
    let prosody = Prosody {
        encoded: Tensor::zeros([1, 1, 1], &device),
        durations: Vec::new(),
        pitch: recorded(&fixture, "pitch", &device),
        energy: recorded(&fixture, "energy", &device),
        aligned: recorded(&fixture, "aligned", &device),
    };
    let mut drawn = 0;
    let pinned_noise = || {
        drawn += 1;
        let sample = (drawn - 1) / HARMONICS + 1;
        f64::from((sample as f32 * NOISE_STEP).sin())
    };

    let excitation = kokoro.excitation(&prosody.pitch, pinned_noise);
    let spectrum = kokoro.spectrum(
        &prosody,
        &floats(&fixture, "style"),
        &recorded(&fixture, "source_stft", &device),
    );

    let excitation = excitation.into_data();
    let relative = apart(
        excitation.as_slice::<f32>().expect("f32 data"),
        &floats(&fixture, "source"),
        "source",
    );
    assert!(
        relative <= EXCITATION_TOLERANCE,
        "the excitation is {relative} from the export's, relative to its size"
    );
    let kept = fixture
        .tensor("last_conv")
        .expect("a recorded tensor")
        .shape()[1];
    assert_matches_reference(spectrum.narrow(2, 0, kept), &fixture, "last_conv");
}

#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn the_rules_write_digits_out_as_sherpa_did() {
    let rules = files(RULES);
    let rules = Rules::read(&rules.each_ref().map(Vec::as_slice)).expect("the fetched rules");

    for line in RULED.lines() {
        let (text, written) = line.split_once('\t').expect("a text and what it became");
        assert_eq!(rules.rewrite(text), written, "for {text}");
    }
}

/// What is written before the rule files see a text is what they then write
/// out as it is said, which they did not from the digits alone.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn numbers_are_written_out_as_they_are_said() {
    let rules = files(RULES);
    let rules = Rules::read(&rules.each_ref().map(Vec::as_slice)).expect("the fetched rules");

    for (text, written) in [
        ("面積3,445平方公里", "面積三千四百四十五平方公里"),
        ("2,000元", "二千元"),
        ("早上8:05到14:00", "早上八點零五分到十四點"),
        ("2萬8000名", "兩萬八千名"),
        ("12月2日有2人", "十二月二日有兩人"),
        ("110人，1100元", "一百一十人，一千一百元"),
        ("民國110年5月", "民國一百一十年五月"),
        ("打110", "打一一零"),
        ("02-2383-1000", "零二,二三八三,一零零零"),
        ("10-12人", "十到十二人"),
        ("5-10%", "五到百分之十"),
        ("２０２６年", "二零二六年"),
    ] {
        let spelled = spell_out(text, Script::Traditional);
        assert_eq!(rules.rewrite(&spelled.text), written, "for {text}");
    }
}

/// Samples spoken for each frame a phoneme lasts.
const SAMPLES_PER_FRAME: usize = 600;

/// As many of 你, three phonemes each, as can be said at once.
const FILLING: usize = 170;

/// The fixture's sentence said from its text comes out as long as the
/// export's durations make it, which it only does if the text became the
/// fixture's phonemes between their pads, and is left where its last
/// phoneme ends, before the pad after it.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn a_sentence_is_said_from_its_text_and_longer_at_a_slower_pace() {
    let fixture = SafeTensors::deserialize(FIXTURE).expect("a readable fixture");
    let durations = integers(&fixture, "durations");
    let frames: i64 = durations.iter().sum();
    let trailing_pad = *durations.last().expect("a pad") as usize;
    let kokoro = kokoro(&Device::flex());

    let say = |text: &str, speaker, pace| kokoro.say(&[text], &[], speaker, pace);
    let spoken = |text: &str, pace| {
        let said = say(text, SPEAKER, pace).expect("it is said");
        said.expect("a sentence the lexicons hold")
    };

    let said = spoken(SENTENCE, AS_TRAINED);
    let slowly = spoken(SENTENCE, 0.5);

    let samples = said.samples.into_data();
    let samples = samples.as_slice::<f32>().expect("f32 data");
    assert_eq!(samples.len(), frames as usize * SAMPLES_PER_FRAME);
    let last_phoneme_ends = samples.len() - trailing_pad * SAMPLES_PER_FRAME;
    assert_eq!(said.leaves, [last_phoneme_ends]);
    assert!(samples.iter().all(|sample| sample.abs() <= 1.0));
    assert!(samples.iter().any(|sample| sample.abs() > 0.1));
    assert!(slowly.samples.dims()[0] > samples.len());
    assert!(spoken("……", AS_TRAINED).samples.dims()[0] > 0);
    let filling = spoken(&"你".repeat(FILLING), AS_TRAINED);
    let over = spoken(&"你".repeat(FILLING + 1), AS_TRAINED);
    assert!(over.samples.dims()[0] > filling.samples.dims()[0]);
    let unsayable = say("zzzzzz", SPEAKER, AS_TRAINED);
    assert!(matches!(unsayable, Ok(None)));
    assert!(say(SENTENCE, kokoro.speakers(), AS_TRAINED).is_err());
    assert!(say(SENTENCE, SPEAKER, 0.0).is_err());
}

/// A sentence of more phonemes than are said at once is said in pieces,
/// each as long as its frames make it, and every word is left after the
/// one before it, the last inside the clip.
#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn a_sentence_said_in_pieces_is_left_word_by_word_across_them() {
    let kokoro = kokoro(&Device::flex());
    let clause = ["我們", "今天", "去", "公園", "走走", "，"];
    let words: Vec<&str> = clause
        .iter()
        .cycle()
        .take(clause.len() * 40)
        .copied()
        .collect();
    assert!(kokoro.spell(&words, &[]).ids.len() > 2 * FILLING * 3);

    let said = kokoro
        .say(&words, &[], SPEAKER, AS_TRAINED)
        .expect("samples");
    let said = said.expect("words the lexicons hold");

    let [samples] = said.samples.dims();
    assert_eq!(samples % SAMPLES_PER_FRAME, 0);
    assert_eq!(said.leaves.len(), words.len());
    assert!(
        said.leaves.windows(2).all(|pair| pair[0] < pair[1]),
        "{:?}",
        said.leaves
    );
    let last = *said.leaves.last().expect("a word");
    assert!(last < samples && samples - last < Kokoro::SAMPLE_RATE as usize);
}

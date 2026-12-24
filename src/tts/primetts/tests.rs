//! The voice read from a checkpoint written out by hand: small enough to
//! need no download, and shaped as the real one is.

use burn::prelude::*;

use super::{Phones, PrimeTts, PrimeTtsFiles};
use crate::tts::Error;
use crate::tts::test_checkpoint::{weighted as conv, written};

const CONFIG: &str = r#"{
    "data": { "sampling_rate": 16000 },
    "model": {
        "n_heads": 2, "n_layers": 1, "subbands": 4,
        "gen_istft_n_fft": 16, "gen_istft_hop_size": 4,
        "upsample_rates": [4, 4], "resblock_dilation_sizes": [[1]]
    }
}"#;

/// Samples the voice speaks for each frame: two upsamplings of four, a hop
/// of four and four sub-bands.
const SAMPLES_A_FRAME: usize = 256;

const SPEAKERS: usize = 2;
const SYMBOLS: usize = 7;

const SYMBOL_TABLE: &str = r#"{"symbols": ["_blank", "_pad", "UNK", "SP", "ㄏ", "ㄠ", ","]}"#;
const LEXICON: &str = r#"{"characters": {"好": "ㄏㄠ2"}, "phrases": {}}"#;
const WIDTH: usize = 4;

fn norm(name: &str, width: usize) -> [(String, Vec<usize>); 2] {
    ["gamma", "beta"].map(|part| (format!("{name}.{part}"), vec![width]))
}

/// Every tensor of a voice four channels wide with one encoder layer and
/// one residual block a step.
fn tensors() -> Vec<(String, Vec<usize>)> {
    let mut tensors = vec![("emb_g.weight".to_owned(), vec![SPEAKERS, WIDTH])];
    tensors.extend(encoder_tensors());
    tensors.extend(duration_tensors());
    tensors.extend(flow_tensors());
    tensors.extend(decoder_tensors());
    tensors
}

fn encoder_tensors() -> Vec<(String, Vec<usize>)> {
    let mut tensors = vec![
        ("enc_p.emb_phone.weight".to_owned(), vec![SYMBOLS, WIDTH]),
        ("enc_p.emb_tone.weight".to_owned(), vec![3, WIDTH]),
        ("enc_p.emb_lang.weight".to_owned(), vec![2, WIDTH]),
    ];
    let attention = "enc_p.encoder.attn_layers.0";
    for part in ["conv_q", "conv_k", "conv_v", "conv_o"] {
        tensors.extend(conv(
            &format!("{attention}.{part}"),
            [WIDTH, WIDTH, 1],
            WIDTH,
        ));
    }
    for part in ["emb_rel_k", "emb_rel_v"] {
        tensors.push((format!("{attention}.{part}"), vec![1, 9, WIDTH / 2]));
    }
    tensors.extend(norm("enc_p.encoder.norm_layers_1.0", WIDTH));
    tensors.extend(norm("enc_p.encoder.norm_layers_2.0", WIDTH));
    tensors.extend(conv("enc_p.encoder.ffn_layers.0.conv_1", [8, WIDTH, 3], 8));
    tensors.extend(conv(
        "enc_p.encoder.ffn_layers.0.conv_2",
        [WIDTH, 8, 3],
        WIDTH,
    ));
    tensors.extend(conv("enc_p.proj", [2 * WIDTH, WIDTH, 1], 2 * WIDTH));
    tensors
}

fn duration_tensors() -> Vec<(String, Vec<usize>)> {
    let mut tensors = conv("dp.cond", [WIDTH, WIDTH, 1], WIDTH).to_vec();
    tensors.extend(conv("dp.conv_1", [6, WIDTH, 3], 6));
    tensors.extend(norm("dp.norm_1", 6));
    tensors.extend(conv("dp.conv_2", [6, 6, 3], 6));
    tensors.extend(norm("dp.norm_2", 6));
    tensors.extend(conv("dp.proj", [1, 6, 1], 1));
    tensors
}

fn flow_tensors() -> Vec<(String, Vec<usize>)> {
    let (half, gates) = (WIDTH / 2, 2 * WIDTH);
    let mut tensors = Vec::new();
    for coupling in [0, 2, 4, 6] {
        let flow = format!("flow.flows.{coupling}");
        tensors.extend(conv(&format!("{flow}.pre"), [WIDTH, half, 1], WIDTH));
        tensors.extend(conv(
            &format!("{flow}.enc.cond_layer"),
            [4 * gates, WIDTH, 1],
            4 * gates,
        ));
        for gated in 0..4 {
            let passed_on = if gated == 3 { WIDTH } else { gates };
            tensors.extend(conv(
                &format!("{flow}.enc.in_layers.{gated}"),
                [gates, WIDTH, 5],
                gates,
            ));
            tensors.extend(conv(
                &format!("{flow}.enc.res_skip_layers.{gated}"),
                [passed_on, WIDTH, 1],
                passed_on,
            ));
        }
        tensors.extend(conv(&format!("{flow}.post"), [half, WIDTH, 1], half));
    }
    tensors
}

fn decoder_tensors() -> Vec<(String, Vec<usize>)> {
    let mut tensors = conv("dec.conv_pre", [8, WIDTH, 7], 8).to_vec();
    // A transposed convolution stores its input channels first.
    tensors.extend(conv("dec.ups.0", [8, 4, 16], 4));
    tensors.extend(conv("dec.resblocks.0.convs1.0", [4, 4, 3], 4));
    tensors.extend(conv("dec.resblocks.0.convs2.0", [4, 4, 3], 4));
    tensors.extend(conv("dec.ups.1", [4, 2, 16], 2));
    tensors.extend(conv("dec.resblocks.1.convs1.0", [2, 2, 3], 2));
    tensors.extend(conv("dec.resblocks.1.convs2.0", [2, 2, 3], 2));
    tensors.extend(conv("dec.subband_conv_post", [72, 2, 7], 72));
    tensors
}

fn small(config: &str, tensors: &[(String, Vec<usize>)]) -> Result<PrimeTts, Error> {
    let files = PrimeTtsFiles {
        config: config.as_bytes(),
        weights: written(tensors),
        symbols: SYMBOL_TABLE.as_bytes(),
        lexicon: LEXICON.as_bytes(),
        english: b"",
        rules: &[],
    };
    PrimeTts::load(files, &Device::flex())
}

const PHONES: Phones<'static> = Phones {
    ids: &[0, 1, 0, 4, 0],
    tones: &[0, 2, 0, 1, 0],
    languages: &[0, 0, 0, 1, 0],
};

#[test]
fn a_sentence_is_spoken_and_each_word_left_where_its_last_symbol_ends() {
    let voice = small(CONFIG, &tensors()).expect("a voice");
    let words = ["好", "，", "「", "好"];

    let said = voice.say(&words, 1, 1.0).expect("samples");
    let said = said.expect("words that are voiced");

    let [samples] = said.samples.dims();
    assert!(samples > 0 && samples % SAMPLES_A_FRAME == 0);
    assert!(said.leaves.is_sorted(), "{:?}", said.leaves);
    assert!(said.leaves[0] > 0);
    assert_eq!(said.leaves[2], said.leaves[1]);
    assert_eq!(said.leaves[3], samples);
}

#[test]
fn the_frames_a_prior_gives_are_the_samples_spoken() {
    let voice = small(CONFIG, &tensors()).expect("a voice");

    let prior = voice.prior(&PHONES, 1, 1.0).expect("a prior");
    let latent = voice.latent(&prior, 1, || 0.5).expect("a latent");
    let samples = voice.speak(voice.spectrum(latent));

    let frames: usize = prior.durations.iter().sum();
    assert!(frames > 0, "no symbol lasted");
    assert_eq!(samples.dims(), [frames * SAMPLES_A_FRAME]);
}

#[test]
fn a_sentence_nothing_is_read_of_is_none() {
    let voice = small(CONFIG, &tensors()).expect("a voice");

    assert!(matches!(voice.say(&["，", " "], 0, 1.0), Ok(None)));
    assert!(matches!(voice.say(&[], 0, 1.0), Ok(None)));
}

#[test]
fn symbols_predicted_to_last_no_frames_are_a_failure() {
    let voice = small(CONFIG, &tensors()).expect("a voice");
    let mut prior = voice.prior(&PHONES, 1, 1.0).expect("a prior");
    prior.durations.fill(0);

    let refusal = voice.latent(&prior, 1, || 0.5);

    assert!(matches!(refusal, Err(Error::Silent)));
}

#[test]
fn a_checkpoint_holding_a_tensor_the_voice_does_not_read_is_refused() {
    let mut tensors = tensors();
    tensors.push(("dp.flows.0.weight".to_owned(), vec![1]));

    let refusal = small(CONFIG, &tensors).expect_err("a tensor too many");

    assert!(matches!(refusal, Error::Mismatch { unused, .. } if unused == ["dp.flows.0.weight"]));
}

#[test]
fn a_voice_at_another_rate_is_refused() {
    let config = CONFIG.replace("16000", "24000");

    let refusal = small(&config, &tensors()).expect_err("another rate");

    assert!(matches!(refusal, Error::Inconsistent(_)), "{refusal:?}");
}

#[test]
fn what_the_voice_has_no_row_for_is_refused() {
    let voice = small(CONFIG, &tensors()).expect("a voice");
    let refused = |[ids, tones, languages]: [&[u32]; 3], speaker: usize, pace: f32| {
        let phones = Phones {
            ids,
            tones,
            languages,
        };
        matches!(voice.prior(&phones, speaker, pace), Err(Error::Request(_)))
    };
    let said = [PHONES.ids, PHONES.tones, PHONES.languages];
    let blanks: &[u32] = &[0; 3];

    assert!(refused(said, SPEAKERS, 1.0));
    assert!(refused(said, 0, 0.0));
    assert!(refused([&[0, 7, 0], blanks, blanks], 0, 1.0));
    assert!(refused([blanks, &[0, 3, 0], blanks], 0, 1.0));
    assert!(refused([blanks, blanks, &[0, 2, 0]], 0, 1.0));
    assert!(refused([blanks, &[0; 2], blanks], 0, 1.0));
    assert!(refused([&[], &[], &[]], 0, 1.0));
    assert!(!refused(said, 0, 1.0));
}

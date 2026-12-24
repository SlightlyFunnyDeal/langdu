//! The voice read from a checkpoint written out by hand: small enough to
//! need no download, and shaped as the real one is.

use burn::prelude::*;

use self::checkpoint::{LONGEST, POSITIONS, STYLE, tensors};
use super::{Kokoro, KokoroFiles, PADS};
use crate::tts::Error;
use crate::tts::test_checkpoint::written;

mod checkpoint;

/// The vocabulary is the lexicon tests' own.
const CONFIG: &str = r#"{
    "n_layer": 1,
    "style_dim": 4,
    "plbert": { "num_attention_heads": 2, "num_hidden_layers": 1 },
    "istftnet": {
        "upsample_rates": [2, 2],
        "resblock_dilation_sizes": [[1, 3]],
        "gen_istft_n_fft": 4,
        "gen_istft_hop_size": 2
    },
    "vocab": {" ": 16, ",": 3, ".": 4, "h": 50, "i": 51, "w": 65,
        "ㄋ": 73, "ㄏ": 88, "ㄠ": 108, "ㄧ": 127, "2": 172, "3": 169}
}"#;

const LEXICON: &str = "你 ㄋ ㄧ 3\n好 ㄏ ㄠ 3\n";

/// Samples the voice speaks for each frame: two values of the pitch, each
/// held for two upsamplings of two and a hop of two.
const SAMPLES_A_FRAME: usize = 16;

const SPEAKERS: usize = 2;

/// Every speaker's styles: a row for each length of utterance the ALBERT
/// has positions for, each row both halves of a style.
fn voices() -> Vec<u8> {
    let numbers = SPEAKERS * (POSITIONS - PADS) * 2 * STYLE;
    (0..numbers)
        .flat_map(|at| (at as f32 / numbers as f32).to_le_bytes())
        .collect()
}

fn small(tensors: &[(String, Vec<usize>)]) -> Result<Kokoro, Error> {
    let voices = voices();
    let files = KokoroFiles {
        config: CONFIG.as_bytes(),
        weights: written(tensors),
        voices: &voices,
        lexicons: &[LEXICON.as_bytes()],
        rules: &[],
    };
    Kokoro::load(files, &Device::flex())
}

/// The weights are no voice's, so what is held is the timing: every
/// sample belongs to a frame, and the last word leaves where the pad after
/// it starts, which lasts a frame or more.
#[test]
fn a_sentence_is_spoken_and_each_word_left_where_its_phonemes_end() {
    let voice = small(&tensors()).expect("a voice");

    let said = voice.say(&["你", "好"], &[], 1, 1.0).expect("samples");
    let said = said.expect("words the lexicon holds");

    let [samples] = said.samples.dims();
    assert!(samples > 0 && samples % SAMPLES_A_FRAME == 0, "{samples}");
    let [first, last] = said.leaves[..] else {
        panic!("{:?} for two words", said.leaves);
    };
    assert!(
        0 < first && first < last && last < samples,
        "{first}, {last}"
    );
    let trailing_pad = samples - last;
    assert_eq!(trailing_pad % SAMPLES_A_FRAME, 0);
    assert!(trailing_pad <= LONGEST * SAMPLES_A_FRAME, "{trailing_pad}");
}

#[test]
fn a_sentence_no_lexicon_holds_a_word_of_is_none() {
    let voice = small(&tensors()).expect("a voice");

    assert!(matches!(voice.say(&["zzz"], &[], 0, 1.0), Ok(None)));
    assert!(matches!(voice.say(&[], &[], 0, 1.0), Ok(None)));
}

#[test]
fn a_checkpoint_holding_a_tensor_the_voice_does_not_read_is_refused() {
    let mut tensors = tensors();
    tensors.push(("decoder.module.decode.2.norm1.fc.bias".to_owned(), vec![1]));

    let refusal = small(&tensors).expect_err("a tensor too many");

    assert!(
        matches!(&refusal, Error::Mismatch { unused, .. }
            if unused == &["decoder.module.decode.2.norm1.fc.bias"]),
        "{refusal:?}"
    );
}

#[test]
fn a_speaker_the_voice_lacks_is_refused() {
    let voice = small(&tensors()).expect("a voice");

    assert_eq!(voice.speakers(), SPEAKERS);
    assert!(matches!(
        voice.say(&["好"], &[], SPEAKERS, 1.0),
        Err(Error::Request(_))
    ));
}

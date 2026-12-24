//! The ids the fetched checkpoints' tokenizers give, written down.
//!
//! The voice's parity and every translation rest on a sentence becoming the
//! same ids it became when they were measured, which a release of the
//! tokenizer library could change with no test of the models noticing.

use super::support::{TRANSLATORS, checkpoint, has_translator, model_file};
use crate::tts::tokenizer::TextTokenizer;

/// What the talker's template opens with, ahead of every sentence.
const TALKER_ROLE: &[u32] = &[151_644, 77_091, 198];

/// Sentences, and the ids both checkpoints' tokenizers read each of them as.
const SENTENCES: &[(&str, &[u32])] = &[
    ("今天天氣很好。", &[100_644, 35_727, 104_200, 101_243, 1773]),
    (
        "「你要是走了，就別再回來。」她說。",
        &[
            12_881, 56_568, 104_806, 104_398, 3837, 80_158, 100_915, 87_256, 115_030, 1773, 10_429,
            99_517, 100_379, 1773,
        ],
    ),
    (
        "外面的雨還沒有停，屋簷下積了一灘水。",
        &[
            102_586, 9370, 100_029, 100_442, 104_106, 94_375, 3837, 100_436, 99_402, 115, 16_872,
            103_315, 99_593, 65_185, 246, 52_510, 1773,
        ],
    ),
    (
        "那一年的冬天特別冷，冷得連話都說不出口，街上的人都把臉埋進圍巾裡，誰也不看誰一眼。",
        &[
            99_212, 100_695, 9370, 105_491, 107_822, 99_476, 3837, 99_476, 49_828, 87_946, 86_077,
            71_268, 100_379, 101_480, 39_426, 3837, 99_913, 101_913, 100_328, 99_360, 106_832,
            105_030, 100_814, 108_703, 103_203, 100_501, 3837, 108_908, 99_744, 50_930, 108_908,
            105_065, 1773,
        ],
    ),
    ("9/11 二十年", &[24, 14, 16, 16, 220, 112_405]),
    (
        "AI晶片需求NVIDIA GPU",
        &[15_469, 100_550, 34_718, 100_354, 45, 29_352, 22_670],
    ),
    (
        "他在2024年買了3本書，花了1,250元。",
        &[
            104_677, 17, 15, 17, 19, 7948, 102_810, 34_187, 18, 116_478, 3837, 108_225, 16, 11, 17,
            20, 15, 23_305, 1773,
        ],
    ),
];

/// A turn in the translator's template's own shape, so that its control
/// tokens are pinned beside the sentences.
const TEMPLATE_TURN: &[(&str, &[u32])] = &[(
    "<|im_start|>user\n今天天氣很好。<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n",
    &[
        151_644, 872, 198, 100_644, 35_727, 104_200, 101_243, 1773, 151_645, 198, 151_644, 77_091,
        198, 151_667, 271, 151_668, 271,
    ],
)];

/// The role is the template's control tokens kept whole, which is the only
/// reason a sentence lands where the prompt expects it; an empty sentence
/// is the role alone.
#[test]
#[ignore = "needs the downloaded model"]
fn the_talkers_tokenizer_gives_the_ids_it_always_gave() {
    let tokenizer =
        TextTokenizer::from_json_bytes(&checkpoint("tokenizer.json")).expect("a tokenizer");

    for (sentence, ids) in SENTENCES {
        let prompt = tokenizer.encode_prompt(sentence).expect("it encodes");
        assert_eq!(prompt.role, TALKER_ROLE, "the role ahead of {sentence:?}");
        assert_eq!(prompt.content, *ids, "{sentence:?}");
    }

    let empty = tokenizer.encode_prompt("").expect("it encodes");
    assert_eq!(empty.role, TALKER_ROLE, "the role ahead of nothing");
    assert!(empty.content.is_empty(), "{:?}", empty.content);
}

#[test]
#[ignore = "needs the downloaded model"]
fn the_translators_tokenizer_gives_the_ids_it_always_gave() {
    if !has_translator(TRANSLATORS[0]) {
        return;
    }
    let tokenizer = TextTokenizer::from_json_bytes(&model_file(TRANSLATORS[0], "tokenizer.json"))
        .expect("a tokenizer");

    for (text, ids) in SENTENCES.iter().chain(TEMPLATE_TURN) {
        let encoded = tokenizer.encode(text).expect("it encodes");
        assert_eq!(encoded, *ids, "{text:?}");
    }
}

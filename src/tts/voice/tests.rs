//! What a voice promises, against the shrunk fixture.

use std::cell::Cell;

use super::*;
use crate::tts::fixture::small_voice;

/// The real checkpoints' shapes, shrunk to what a test can build in memory.
fn voice() -> Voice {
    small_voice(&Device::flex())
}

fn options(max_frames: usize) -> SpeechOptions {
    SpeechOptions {
        sampling: Sampling {
            max_frames,
            ..Sampling::greedy()
        },
        ..SpeechOptions::default()
    }
}

#[test]
fn a_sentence_becomes_a_group_for_every_frame() {
    let voice = voice();

    let grid = voice.generate("讀書", &options(6)).expect("speaks");

    let [groups, frames] = grid.dims();
    assert_eq!(groups, voice.config.talker.num_code_groups);
    assert_eq!(frames, 6);
}

/// The talker ends an utterance by choosing one particular token, and the
/// only way to know it would have chosen it is to have watched it do so.
#[test]
fn the_token_that_ends_an_utterance_stops_it() {
    let mut voice = voice();

    let spoken = voice.generate("讀書", &options(4)).expect("speaks");
    let opening = spoken
        .narrow(0, 0, 1)
        .narrow(1, 0, 1)
        .into_data()
        .as_slice::<i32>()
        .expect("int data")[0] as u32;

    voice.config.talker.codec_eos_token_id = opening;
    let error = voice
        .generate("讀書", &options(4))
        .expect_err("it ends the utterance at once");

    assert!(matches!(error, Error::Silent), "{error}");
}

/// Reaching the cap is not a failure: the reference stops there and keeps
/// what it has, so a runaway sentence is cut rather than lost.
#[test]
fn reaching_the_cap_keeps_what_was_spoken() {
    let voice = voice();

    let grid = voice.generate("讀書", &options(3)).expect("speaks");

    assert_eq!(grid.dims()[1], 3);
}

/// Asking for no frames is the caller's doing, not the talker's — it is
/// never reached — so it reports what was asked for rather than blaming
/// the utterance for ending early.
#[test]
fn asking_for_no_frames_at_all_is_an_error() {
    let voice = voice();

    let error = voice
        .generate("讀書", &options(0))
        .expect_err("no room to speak");

    assert!(format!("{error}").contains("no room to speak"), "{error}");
}

#[test]
fn a_voice_the_checkpoint_does_not_hold_is_an_error() {
    let voice = voice();
    let asked = SpeechOptions {
        speaker: Some("nobody".to_string()),
        ..options(4)
    };

    let error = voice.generate("讀書", &asked).expect_err("no such voice");

    assert!(format!("{error}").contains("nobody"), "{error}");
}

#[test]
fn a_language_the_checkpoint_does_not_hold_is_an_error() {
    let voice = voice();
    let asked = SpeechOptions {
        language: Some("klingon".to_string()),
        ..options(4)
    };

    let error = voice
        .generate("讀書", &asked)
        .expect_err("no such language");

    assert!(format!("{error}").contains("klingon"), "{error}");
}

/// A sentence that fills the checkpoint's trained context on its own
/// leaves no position to speak from.
#[test]
fn a_sentence_longer_than_the_checkpoint_can_address_is_an_error() {
    let mut voice = voice();
    voice.config.talker.max_position_embeddings = 4;

    let error = voice
        .generate("讀書", &options(4))
        .expect_err("a sentence past the checkpoint's reach");

    assert!(format!("{error}").contains("positions"), "{error}");
}

fn tokens(grid: Tensor<2, Int>) -> Vec<i32> {
    grid.into_data()
        .as_slice::<i32>()
        .expect("int data")
        .to_vec()
}

/// The claim the whole batch rests on: rows are independent, so what a
/// sentence says among others of unequal length — padded, and sharing a
/// mask and a step with them — is what it says alone.
#[test]
fn every_row_of_a_batch_says_what_it_says_alone() {
    let voice = voice();
    let texts = ["讀書", "讀書很好。", "讀書很"];

    let alone: Vec<Vec<i32>> = texts
        .iter()
        .map(|text| tokens(voice.generate(text, &options(5)).expect("speaks")))
        .collect();

    let mut batched = vec![Vec::new(); texts.len()];
    voice
        .generate_each(
            &texts,
            &options(5),
            |row, grid| batched[row] = tokens(grid.expect("the row speaks")),
            || true,
        )
        .expect("the batch speaks");

    assert_eq!(batched, alone);
}

/// A row that never ends is cut at what its own sentence allows, and handed
/// over there, while a longer one beside it speaks on to its own.
#[test]
fn a_row_is_capped_by_its_own_sentence() {
    let mut voice = voice();
    // Past every cap, or the reach would stop both rows together.
    voice.config.talker.max_position_embeddings = 256;
    let texts = ["讀書", "讀書很好。"];
    let caps = texts.map(frames_for);
    let alone = texts.map(|text| tokens(voice.generate(text, &options(200)).expect("speaks")));

    let steps = Cell::new(0);
    let mut heard = Vec::new();
    voice
        .generate_each(
            &texts,
            &options(200),
            |row, grid| {
                let grid = grid.expect("the row speaks");
                heard.push((row, steps.get(), grid.dims()[1], tokens(grid)));
            },
            || {
                steps.set(steps.get() + 1);
                true
            },
        )
        .expect("the batch speaks");

    let [short, long] = alone;
    assert_eq!(
        heard,
        [
            (0, caps[0] + 1, caps[0], short),
            (1, caps[1], caps[1], long)
        ]
    );
}

/// A row is cut out of the frames the whole batch spoke, and comes back
/// as the grid a decoder reads: one row of codebooks by frames.
#[test]
fn a_row_is_cut_out_of_what_the_batch_spoke() {
    let device = Device::flex();
    let frames = vec![
        Tensor::<3, Int>::from_ints([[[1, 2]], [[3, 4]], [[5, 6]]], &device),
        Tensor::<3, Int>::from_ints([[[7, 8]], [[9, 10]], [[11, 12]]], &device),
    ];
    let mut speaking = vec![true; 3];
    let mut answered = Vec::new();

    for (row, grid) in stop(1..2, &mut speaking, &frames) {
        answered.push((row, tokens(grid.expect("two frames"))));
    }

    assert_eq!(answered, [(1, vec![3, 9, 4, 10])]);
    assert_eq!(speaking, [true, false, true], "another row was stopped");
}

/// A row that drew no frame at all is an utterance that ended before it
/// began, and it says so for itself rather than for the batch.
#[test]
fn a_row_with_no_frames_is_silent() {
    let empty: Vec<Tensor<3, Int>> = Vec::new();
    let mut speaking = vec![true];

    let stopped = stop(0..1, &mut speaking, &empty);

    assert!(matches!(stopped.first(), Some((0, Err(Error::Silent)))));
}

/// A row is stopped once. Asking again after it has stopped — which the
/// drain at the end of the loop does for every row — must not answer for
/// it a second time.
#[test]
fn a_row_already_stopped_is_not_stopped_again() {
    let device = Device::flex();
    let frames = vec![Tensor::<3, Int>::from_ints([[[1, 2]], [[3, 4]]], &device)];
    let mut speaking = vec![true; 2];

    let first = stop(0..2, &mut speaking, &frames);
    let again = stop(0..2, &mut speaking, &frames);

    assert_eq!(
        first.iter().map(|(row, _)| *row).collect::<Vec<_>>(),
        [0, 1]
    );
    assert!(again.is_empty(), "a stopped row answered a second time");
}

/// Every sentence is answered for exactly once, whether it spoke or not.
#[test]
fn a_batch_answers_for_every_sentence_it_was_given() {
    let voice = voice();
    let texts = ["讀書", "讀書很好。", "讀書很", "好"];

    let mut answers = vec![0; texts.len()];
    voice
        .generate_each(&texts, &options(3), |row, _| answers[row] += 1, || true)
        .expect("the batch speaks");

    assert_eq!(answers, vec![1; texts.len()]);
}

/// A caller that never wanted the batch gets no row and no work.
#[test]
fn a_batch_cancelled_before_it_begins_speaks_nothing() {
    let voice = voice();
    let texts = ["讀書", "讀書很好。"];

    let mut answered = 0;
    let asked = voice.generate_each(&texts, &options(8), |_, _| answered += 1, || false);

    assert!(matches!(asked, Err(Error::Cancelled)), "{asked:?}");
    assert_eq!(answered, 0, "a cancelled batch handed a row over");
}

/// Cancelling stops the loop where it is rather than at the budget,
/// which is what bounds how long a caller waits to have its device back.
#[test]
fn a_batch_cancelled_partway_stops_there() {
    let voice = voice();
    let stop_after = 3;
    let mut frames = 0;

    let asked = voice.generate_each(
        &["讀書", "讀書很好。"],
        &options(32),
        |_, _| {},
        || {
            frames += 1;
            frames <= stop_after
        },
    );

    assert!(matches!(asked, Err(Error::Cancelled)), "{asked:?}");
    assert_eq!(frames, stop_after + 1, "it ran past the cancellation");
}

/// Several sentences spoken together decode the way one does.
#[test]
fn a_batch_decodes_each_row_to_its_own_audio() {
    let voice = voice();
    let texts = ["讀書", "讀書很好。"];

    let mut lengths = vec![0; texts.len()];
    voice
        .say_each(
            &texts,
            &options(4),
            |row, audio| lengths[row] = audio.expect("the row speaks").dims()[0],
            || true,
        )
        .expect("the batch speaks");

    assert!(lengths.iter().all(|samples| *samples > 0), "{lengths:?}");
    assert_eq!(lengths[0], lengths[1], "equal frames, equal samples");
}

#[test]
fn the_frames_it_chose_decode_to_audio() {
    let voice = voice();
    let frame = voice.config.talker.num_code_groups;

    let audio = voice.say("讀書", &options(4)).expect("speaks");

    let samples = audio.dims()[0];
    assert_eq!(samples % 16, 0, "{samples} is not whole frames of audio");
    assert!(samples > 0, "no audio at all");
    assert_eq!(voice.sample_rate(), 24_000);
    assert_eq!(frame, 4);
}

/// The names a voice is asked for by are the checkpoint's, each of which it
/// speaks in.
#[test]
fn the_speakers_are_the_checkpoints_own() {
    let voice = voice();

    let mut speakers = voice.speakers().peekable();

    assert!(speakers.peek().is_some(), "the fixture names no speaker");
    for speaker in speakers {
        assert!(
            voice.config.talker.speaker_id(speaker).is_some(),
            "{speaker}"
        );
    }
}

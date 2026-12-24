//! The loop, on a model small enough to build in memory.
//!
//! What it draws is whatever an uninitialised model draws, so the tests
//! decide when a row ends by naming the tokens that end one: every token, or
//! none of them. What a real checkpoint stops at is `tts::tests::translation`'s,
//! against a reference that stopped where it stopped.

use super::*;

use crate::tts::test_checkpoint::{small_translator, tensors, written};

const TOKENIZER_SMALL: &[u8] = include_bytes!("../../../tests/fixtures/tokenizer-small.json");

/// A translator over a model of no training at all, ending its rows on
/// `ends` — every token, none of them, or whichever a test wants.
fn translator(ends: Vec<u32>) -> Translator {
    let device = Device::flex();
    let config = small_translator(true);

    Translator {
        model: config.init(&device),
        tokenizer: TextTokenizer::from_json_bytes(TOKENIZER_SMALL).expect("a tokenizer"),
        config,
        device,
        ends,
    }
}

/// Answers in row order, whichever order the rows ended in.
fn answers(
    translator: &Translator,
    sentences: &[&str],
    options: &TranslateOptions,
) -> Vec<Result<String, Error>> {
    let mut answered: Vec<Option<Result<String, Error>>> =
        (0..sentences.len()).map(|_| None).collect();
    translator
        .translate_each(sentences, options, |row, answer| {
            assert!(answered[row].is_none(), "row {row} answered twice");
            answered[row] = Some(answer);
        })
        .expect("the batch runs");

    answered
        .into_iter()
        .map(|answer| answer.expect("every row is answered"))
        .collect()
}

fn capped(max_tokens: usize) -> TranslateOptions {
    TranslateOptions {
        max_tokens: Some(max_tokens),
        ..TranslateOptions::default()
    }
}

/// A row that fills its allowance keeps what it drew: a translation cut
/// short is worth more than none at all.
#[test]
fn a_row_that_runs_out_of_room_keeps_what_it_drew() {
    let translator = translator(Vec::new());

    let answered = answers(&translator, &["讀書"], &capped(4));

    assert!(answered[0].is_ok(), "{:?}", answered[0]);
}

/// Every row is answered exactly once, which is what the caller counts on to
/// know a batch is settled — the assertion is inside `answers`.
#[test]
fn every_row_of_a_batch_is_answered_once() {
    let translator = translator(Vec::new());

    let answered = answers(&translator, &["讀書", "很好", "讀書很好"], &capped(3));

    assert_eq!(answered.len(), 3);
    assert!(answered.iter().all(Result::is_ok));
}

/// A row that ends before drawing anything answers for itself rather than
/// failing the batch.
#[test]
fn a_row_that_says_nothing_is_silent_rather_than_an_error() {
    let all: Vec<u32> = (0..small_translator(true).vocab_size as u32).collect();
    let translator = translator(all);

    let answered = answers(&translator, &["讀書", "很好"], &capped(8));

    assert!(
        answered
            .iter()
            .all(|answer| matches!(answer, Err(Error::Silent))),
        "{answered:?}"
    );
}

/// A caller that owns the device has to be able to take it back, and a batch
/// runs for tens of seconds.
#[test]
fn a_caller_asking_it_to_stop_is_answered_before_the_next_token() {
    let translator = translator(Vec::new());
    let mut drawn = 0;

    let stopped = translator.translate_while(
        &["讀書"],
        &capped(64),
        |_, _| panic!("nothing is handed over once the batch is abandoned"),
        || {
            drawn += 1;
            drawn <= 3
        },
    );

    assert!(matches!(stopped, Err(Error::Cancelled)), "{stopped:?}");
    assert_eq!(drawn, 4, "it asked once a token and stopped at the answer");
}

/// A prompt that fills the context leaves nothing to answer with, which is a
/// refusal rather than an empty translation.
#[test]
fn a_prompt_with_no_room_left_to_answer_is_refused() {
    let mut translator = translator(Vec::new());
    translator.config.max_position_embeddings = 4;

    let refused = translator.translate_each(&["讀書"], &TranslateOptions::default(), |_, _| {
        panic!("nothing is answered")
    });

    assert!(matches!(refused, Err(Error::Request(_))), "{refused:?}");
}

#[test]
fn a_batch_of_nothing_answers_nothing() {
    let translator = translator(Vec::new());

    let answered = answers(&translator, &[], &capped(4));

    assert!(answered.is_empty());
}

/// Every row's last real position lands in the same column, which is what
/// lets one appended token advance the whole batch.
#[test]
fn the_prompts_are_laid_out_padded_on_the_left() {
    let translator = translator(Vec::new());
    let prompts = vec![vec![5, 6], vec![7, 8, 9, 10]];
    let padded = Padded::over(prompts.iter().map(Vec::len));

    let laid = translator.laid(&padded, &prompts);

    let read: Vec<i32> = laid.into_data().iter::<i32>().collect();
    let filler = translator.config.eos_token_id as i32;
    assert_eq!(read, [filler, filler, 5, 6, 7, 8, 9, 10]);
}

/// A checkpoint whose tokenizer cannot spell the template would have the
/// instructions written out as text and read as the thing to translate, so
/// it is refused where the file is read rather than a sentence at a time.
#[test]
fn a_tokenizer_that_cannot_spell_the_template_is_refused() {
    let config = small_translator(true);
    let stated = serde_json::to_vec(&config).expect("a config");

    let error = Translator::load(
        &stated,
        [written(&tensors(&config))],
        TOKENIZER_SMALL,
        &crate::tts::unstopped(),
        &Device::flex(),
    )
    .expect_err("this tokenizer has no <think> token");

    assert!(format!("{error}").contains("<think>"), "{error}");
}

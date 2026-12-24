//! A sentence the thread is asked to translate again, by the real translator.

use super::{await_reply, loaded_voice};
use crate::client::voice::{Reply, Speech};
use crate::common::batch::Batch;

/// Draws of one sentence. Four in ten came out the same as the first answer
/// when it was measured, so ten alike would be one run in ten thousand.
const DRAWS: usize = 10;

fn english_of(speech: &mut Speech, batch: Batch) -> String {
    assert_eq!(speech.ask(batch).len(), 1, "the thread would not take it");
    let Ok(Reply::Translated(_, english)) = await_reply(speech) else {
        panic!("the sentence was not translated");
    };
    speech.outstanding.clear();
    english.expect("it translates")
}

/// Asked for again, a sentence comes out another way before long, where the
/// first question repeated would not.
#[test]
#[ignore = "needs the downloaded model"]
fn a_sentence_asked_for_again_is_worded_another_way() {
    let (mut speech, synthesis, _) = loaded_voice(true, 2);
    let asked = || vec!["他頭也不回地走了出去。".to_owned()];
    let first = english_of(&mut speech, Batch::Translate(asked()));
    assert_eq!(english_of(&mut speech, Batch::Translate(asked())), first);

    let is_reworded =
        (0..DRAWS).any(|_| english_of(&mut speech, Batch::Retranslate(asked())) != first);

    assert!(is_reworded, "every draw said {first}");
    synthesis.stop();
}

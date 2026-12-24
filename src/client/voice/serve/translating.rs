//! One translation pass: the rows in, the English out.
//!
//! The mirror of the speech pass beside it, and it answers the same way -
//! a row at a time as its own turn ends, a pass the app gave up on
//! reported as its own doing rather than as trouble, and a row the device
//! spoiled refused rather than kept. A translation made through a failed
//! allocation is words rather than silence, which is worse: nothing about
//! it says it was never computed.

use std::time::Instant;

use crate::common::batch::{Batch, longest_row};
use crate::tts::{Filters, TranslateOptions, Translator};

use crate::client::device::device_trouble;
use crate::client::voice::Reply;
use crate::client::voice::serve::wording::untranslatable;
use crate::client::voice::serve::{Pass, TRANSLATING, opening, settled};
use crate::client::voice::stopping::Signals;
use crate::client::wake::Waking;

/// How a sentence is translated anew: what Qwen3's model card gives for the
/// form it is asked in, without the thinking.
const DRAWN: Filters = Filters {
    temperature: 0.7,
    top_k: 20,
    top_p: 0.8,
};

/// How `batch` is translated: the likeliest way, or drawn where its English
/// is wanted anew, since the likeliest is the one it has.
fn options_for(batch: &Batch) -> TranslateOptions {
    match batch {
        Batch::Retranslate(_) => TranslateOptions {
            filters: DRAWN,
            ..TranslateOptions::default()
        },
        Batch::Translate(_) | Batch::Speak(_) => TranslateOptions::default(),
    }
}

/// Translates one batch, sending each row on as its own turn ends.
pub fn answer(
    translator: &Translator,
    batch: &Batch,
    outbox: &Waking<Reply>,
    signals: &Signals,
) -> Pass {
    let asked = batch.sentences();
    let sentences: Vec<&str> = asked.iter().map(String::as_str).collect();

    opening(signals);
    let mut kept = true;
    let mut tokens = 0;
    let began = Instant::now();
    let answered = translator.translate_while(
        &sentences,
        &options_for(batch),
        |row, english| {
            let english = match device_trouble() {
                Some(why) => Err(why),
                None => english.map_err(|error| untranslatable(&asked[row], error)),
            };
            kept &= outbox
                .send(Reply::Translated(asked[row].clone(), english))
                .is_ok();
        },
        || {
            tokens += 1;
            signals.should_carry_on()
        },
    );

    let pass = settled(answered, kept, outbox, signals);
    // No frame cap of its own: how long an answer may run is measured from
    // its own source inside the model, so what is counted here is tokens.
    tracing::info!(
        kind = TRANSLATING,
        rows = asked.len(),
        longest = longest_row(&sentences),
        tokens,
        seconds = began.elapsed().as_secs_f32(),
        outcome = ?pass,
        "a pass ended"
    );
    pass
}

#[cfg(test)]
mod tests {
    use super::options_for;
    use crate::common::batch::Batch;

    /// The likeliest answer is the one a sentence asked for again already
    /// has, so asking for it a second time has to draw.
    #[test]
    fn only_a_sentence_asked_for_again_is_drawn() {
        let asked = || vec!["今天天氣很好。".to_owned()];

        let first = options_for(&Batch::Translate(asked()));
        let again = options_for(&Batch::Retranslate(asked()));

        assert!(first.filters.temperature <= 0.0, "{first:?}");
        assert!(again.filters.temperature > 0.0, "{again:?}");
    }
}

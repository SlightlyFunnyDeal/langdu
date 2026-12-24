//! A batch answered by a voice that reads one sentence at a time.

use std::time::{Duration, Instant};

use crate::common::clip::Spoken;

use crate::client::voice::serve::{Pass, SPEAKING, settled};
use crate::client::voice::{Reply, Signals};
use crate::client::wake::Waking;

/// Speaks a batch's sentences in turn through `say`, sending each on as
/// it ends and stopping between them when asked.
///
/// `say` computes on the CPU, so a graphics card that ran out of memory is
/// left for the pass on it to be judged by, which may be running beside
/// this one.
pub fn answer(
    say: impl Fn(&str) -> Result<Spoken, String>,
    sentences: Vec<String>,
    outbox: &Waking<Reply>,
    signals: &Signals,
) -> Pass {
    signals.take_abandonment();
    let began = Instant::now();
    let mut heard = Duration::ZERO;
    let mut kept = true;
    let rows = sentences.len();
    for sentence in sentences {
        if !signals.should_carry_on() {
            break;
        }
        let spoken = say(&sentence);
        heard += spoken.as_ref().map_or(Duration::ZERO, Spoken::lasting);
        kept &= outbox.send(Reply::Spoke(sentence, spoken)).is_ok();
    }
    let pass = match settled(Ok(()), kept, outbox, signals) {
        Pass::Spoiled => Pass::Ran,
        pass => pass,
    };
    tracing::info!(
        kind = SPEAKING,
        rows,
        seconds = began.elapsed().as_secs_f32(),
        heard = heard.as_secs_f32(),
        outcome = ?pass,
        "a pass ended"
    );
    pass
}

#[cfg(test)]
mod tests {
    use super::answer;
    use crate::client::device::device_trouble;
    use crate::client::fixtures::{fixture_spoken, the_device_runs_out};
    use crate::client::voice::Signals;
    use crate::client::voice::serve::Pass;
    use crate::client::wake::channel;
    use crate::test_process::in_own_process;

    /// Speaks one sentence, `meanwhile` happening as it is spoken.
    fn spoken_while(meanwhile: impl Fn()) -> Pass {
        let (outbox, _inbox) = channel();
        let say = |_: &str| {
            meanwhile();
            Ok(fixture_spoken(&[0.1; 2_400]))
        };
        answer(say, vec!["你好。".to_owned()], &outbox, &Signals::default())
    }

    /// A speaker's sample is spoken beside Qwen3 on the card: clearing its
    /// failure would keep the silence it made as that sentence's clip.
    #[test]
    fn the_cards_failure_is_left_for_the_pass_on_it() {
        in_own_process(
            "client::voice::serve::in_turn::tests::the_cards_failure_is_left_for_the_pass_on_it",
            || {
                the_device_runs_out();

                assert_eq!(spoken_while(|| ()), Pass::Ran);

                assert!(device_trouble().is_some(), "it was forgotten");
            },
        );
    }

    #[test]
    fn a_card_failing_meanwhile_does_not_spoil_what_the_cpu_speaks() {
        in_own_process(
            "client::voice::serve::in_turn::tests::a_card_failing_meanwhile_does_not_spoil_what_the_cpu_speaks",
            || assert_eq!(spoken_while(the_device_runs_out), Pass::Ran),
        );
    }
}

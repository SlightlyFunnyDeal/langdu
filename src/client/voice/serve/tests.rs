//! The thread against the real checkpoints, which is what every test here
//! needs and what none of them has in CI.

mod again;

use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use crate::client::fixtures::{fixture_reader, long_page};
use crate::client::voice::{Checkpoints, Reply, Speech, SynthesisThread, VoiceKind, VoiceState};
use crate::common::batch::Batch;
use crate::common::clip::Spoken;
use crate::test_process::in_own_process;

/// Runs the test `test` here in a process of its own, as `body`: cubecl
/// hands no pool back to the driver, so a model on the card starves on
/// what one before it in the same process still holds.
fn on_the_card(test: &str, body: fn()) {
    in_own_process(&format!("client::voice::serve::tests::{test}"), body);
}

/// Long enough for a cold load and a sentence on either device.
const PATIENCE: Duration = Duration::from_mins(10);

fn await_reply(speech: &Speech) -> Result<Reply, RecvTimeoutError> {
    speech
        .replies
        .lock()
        .expect("the reply lock")
        .recv_timeout(PATIENCE)
}

/// Reads a sentence the whole way through: the checkpoints load, the
/// thread answers, and what comes back is speech rather than silence.
fn speaks_through(on_cpu: bool) {
    let (mut speech, synthesis, rate) = loaded_voice(on_cpu, 2);
    assert_eq!(rate, 24_000);

    let batch = ["今天天氣很好。".to_owned(), "你好世界。".to_owned()];
    speech.ask(Batch::Speak(batch.to_vec()));

    let mut heard = Vec::new();
    for _ in 0..batch.len() {
        let Ok(Reply::Spoke(sentence, spoken)) = await_reply(&speech) else {
            panic!("every sentence of the batch is answered for");
        };
        heard.push(sentence);
        assert_speaks(&spoken.expect("it speaks"), SHORT_SENTENCE_SECONDS);
    }

    heard.sort();
    let mut asked = batch.to_vec();
    asked.sort();
    assert_eq!(heard, asked, "a row of the batch went unanswered");

    synthesis.stop();
}

/// Where the fetched checkpoints are, relative to the repository, for the
/// voice and speaker named.
pub(super) fn fixture_checkpoints(voice: VoiceKind, speaker: &str) -> Checkpoints {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    Checkpoints {
        voice,
        models: root.join(voice.default_models()),
        speaker: speaker.to_owned(),
        translator: Some(root.join(crate::client::paths::DEFAULT_TRANSLATOR)),
    }
}

/// The same, translating with the 1.7B checkpoint.
pub(super) fn larger_translator_checkpoints() -> Checkpoints {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    Checkpoints {
        translator: Some(root.join("models/qwen3-1.7b")),
        ..qwen3_checkpoints()
    }
}

fn qwen3_checkpoints() -> Checkpoints {
    fixture_checkpoints(VoiceKind::Qwen3, VoiceKind::Qwen3.default_speaker())
}

/// A thread with the real checkpoints loaded, ready to be asked for a
/// batch, and the rate it speaks at.
fn loaded_voice(on_cpu: bool, batch: usize) -> (Speech, SynthesisThread, u32) {
    loaded_from(qwen3_checkpoints(), on_cpu, batch)
}

/// The same, from the checkpoints named.
fn loaded_from(
    checkpoints: Checkpoints,
    on_cpu: bool,
    batch: usize,
) -> (Speech, SynthesisThread, u32) {
    let (mut speech, synthesis) = Speech::spawn(checkpoints, fixture_reader(), on_cpu, Some(batch));

    let Ok(Reply::Loaded(loaded)) = await_reply(&speech) else {
        panic!("the load is what the thread answers first");
    };
    let rate = loaded.expect("the checkpoints load");
    speech.state = VoiceState::Ready;

    (speech, synthesis, rate)
}

/// Stopping is what quitting mid-batch waits on, so it has to be
/// cancellation rather than patience: a batch runs for tens of seconds,
/// and a process that exits without waiting takes the graphics driver
/// down around a thread still computing through it.
///
/// It reads through `--cpu` because a second `wgpu` synthesis thread in
/// one process leaves the first one's device pool torn down under it.
/// That is this binary's several voices, not the reader's one.
#[test]
#[ignore = "needs the downloaded model"]
fn a_batch_in_flight_can_be_stopped() {
    let (mut speech, synthesis, _) = loaded_voice(true, 2);
    speech.ask(Batch::Speak(vec![
        "今天天氣很好。".to_owned(),
        "你好世界。".to_owned(),
    ]));

    let started = std::time::Instant::now();
    synthesis.stop();

    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "stopping waited for the batch rather than cancelling it"
    );
}

/// What tells a reading apart from silence, clipping, and noise.
///
/// A sample the device spoiled arrives here as silence rather than as
/// something unrepresentable, the scaling having no room for one, so
/// the peak is what catches a pass that computed nothing.
pub(super) fn assert_speaks(spoken: &Spoken, longest: f32) {
    assert!(!spoken.encoded().is_empty(), "it was encoded to be kept");
    let loudest = spoken.samples().iter().fold(0, |loudest: i32, sample| {
        loudest.max(i32::from(*sample).abs())
    });
    let peak = loudest as f32 / f32::from(i16::MAX);
    assert!(
        (0.05..=1.0).contains(&peak),
        "a peak of {peak} is silence or clipping rather than speech"
    );
    let seconds = spoken.samples().len() as f32 / spoken.sample_rate() as f32;
    assert!(
        (0.5..longest).contains(&seconds),
        "{seconds} seconds is not a reading of that sentence"
    );
}

/// A reading of one short sentence is seconds; the bound is what says a
/// clip is not the whole batch's worth of samples handed to one row.
pub(super) const SHORT_SENTENCE_SECONDS: f32 = 30.0;
/// Passes to allow the page, which needs four and is given room for a
/// device that spoils one and is asked again.
const MOST_PASSES: usize = 12;

/// The longest sentence here is 130 characters, which reads for the best
/// part of a minute.
const LONG_SENTENCE_SECONDS: f32 = 120.0;

/// The batch a reader actually asks for, on the device they actually
/// have: eight sentences at the default width, four of them long.
///
/// Every row must come back as speech. What this catches is not a wrong
/// answer but no answer at all: the device running out of memory, which
/// on the way in was a panic on cubecl's own thread and a reader whose
/// voice never spoke again.
///
/// It is also the check that the port runs on a graphics device at all.
#[test]
#[ignore = "needs the downloaded model and a free GPU"]
fn a_page_of_long_sentences_speaks_on_the_gpu() {
    on_the_card(
        "a_page_of_long_sentences_speaks_on_the_gpu",
        a_page_of_long_sentences_speaks,
    );
}

fn a_page_of_long_sentences_speaks() {
    let page = long_page();
    let (mut speech, synthesis, rate) = loaded_voice(false, page.len());
    assert_eq!(rate, 24_000);
    let mut unspoken = page.clone();
    let mut heard = Vec::new();
    let mut passes = 0;

    while !unspoken.is_empty() {
        assert!(passes < MOST_PASSES, "the page never finished being spoken");
        speech.ask(Batch::Speak(unspoken.clone()));
        let asked = speech.outstanding.len();
        assert!(asked > 0, "a pass carried no sentence at all");
        passes += 1;

        for _ in 0..asked {
            match await_reply(&speech) {
                // A row the device spoiled stays unspoken and is asked
                // for again, which is what the reader's own queue does
                // with it.
                Ok(Reply::Spoke(sentence, Err(_))) => {
                    speech.outstanding.remove(&sentence);
                }
                Ok(Reply::Spoke(sentence, Ok(spoken))) => {
                    assert_speaks(&spoken, LONG_SENTENCE_SECONDS);
                    unspoken.retain(|waiting| *waiting != sentence);
                    speech.outstanding.remove(&sentence);
                    heard.push(sentence);
                }
                Ok(Reply::Abandoned(why)) => panic!("the batch was abandoned: {why}"),
                Ok(Reply::Lost(why)) => panic!("the voice was lost: {why}"),
                _ => panic!("the batch went unanswered"),
            }
        }
    }

    heard.sort();
    let mut asked = page;
    asked.sort();
    assert_eq!(heard, asked, "a sentence of the page went unspoken");
    assert!(
        passes > 1,
        "the whole page fitted one pass, so this no longer reproduces anything"
    );

    synthesis.stop();
}

/// A voice that needs no GPU through the thread a reader's session
/// spawns, which is the one that serves it on a pool of its own. A line
/// with nothing in it to say comes back as a clip of no length, so a page
/// is read on past it, and the sentence with a mark a word, the last at
/// its end.
fn speaks_one_at_a_time(voice: VoiceKind) {
    const ORNAMENT: &str = "★★★";
    let checkpoints = Checkpoints {
        translator: None,
        ..fixture_checkpoints(voice, voice.default_speaker())
    };
    let (mut speech, synthesis) = Speech::spawn(checkpoints, fixture_reader(), true, None);
    assert!(matches!(
        await_reply(&speech),
        Ok(Reply::Loaded(Ok(24_000)))
    ));
    speech.state = VoiceState::Ready;

    let mut said = None;
    for sentence in ["今天天氣很好。", ORNAMENT] {
        speech.outstanding.clear();
        speech.ask(Batch::Speak(vec![sentence.to_owned()]));
        let Ok(Reply::Spoke(_, spoken)) = await_reply(&speech) else {
            panic!("the sentence is answered for");
        };
        let spoken = spoken.expect("it is kept");
        if sentence == ORNAMENT {
            assert_eq!(spoken.samples(), [] as [i16; 0]);
        } else {
            assert_speaks(&spoken, SHORT_SENTENCE_SECONDS);
            said = Some(spoken);
        }
    }
    synthesis.stop();
    let said = said.expect("the sentence was spoken");
    let ends = said.marks().last().map(|mark| mark.byte as usize);
    assert_eq!(ends, Some("今天天氣很好。".len()));
}

#[test]
#[ignore = "needs models/kokoro-v1_1-zh"]
fn kokoro_speaks_on_the_thread_a_session_spawns() {
    speaks_one_at_a_time(VoiceKind::Kokoro);
}

#[test]
#[ignore = "needs models/primetts-v2_1"]
fn primetts_speaks_on_the_thread_a_session_spawns() {
    speaks_one_at_a_time(VoiceKind::PrimeTts);
}

/// The same through `--cpu`, which is what a machine with no usable
/// graphics device falls back to.
#[test]
#[ignore = "needs the downloaded model"]
fn a_sentence_speaks_on_the_cpu() {
    speaks_through(true);
}

/// One sentence translated through the real thread, which is the check
/// that the checkpoint is found, read, and answered from where the
/// reader's own request arrives.
///
/// Through `--cpu` for the reason stopping mid-batch is: a second
/// `wgpu` model in one process starves on what the first is still
/// holding.
#[test]
#[ignore = "needs the downloaded model"]
fn a_sentence_translates_on_the_cpu() {
    let (mut speech, synthesis, _) = loaded_voice(true, 2);

    speech.ask(Batch::Translate(vec!["他頭也不回地走了出去。".to_owned()]));

    let Ok(Reply::Translated(sentence, english)) = await_reply(&speech) else {
        panic!("the sentence was not translated");
    };
    assert_eq!(sentence, "他頭也不回地走了出去。");
    let english = english.expect("it translates");
    assert!(english.is_ascii(), "{english} is not English");
    assert!(english.split_whitespace().count() > 2, "{english}");

    synthesis.stop();
}

/// The claim taking turns rests on, against the card rather than
/// against arithmetic: swapping between the models leaves each of them
/// the whole device, so a page of long sentences still speaks after a
/// translation has been through.
///
/// What this catches is the failure the measurement found - both models
/// resident, the driver out of memory, and a clip of silence kept as a
/// sentence's reading - which is why every row is held to being audible
/// and the pass is held to reporting no trouble.
#[test]
#[ignore = "needs the downloaded models and a free GPU"]
fn the_thread_swaps_between_speaking_and_translating() {
    on_the_card("the_thread_swaps_between_speaking_and_translating", || {
        speaking_and_translating_take_turns(qwen3_checkpoints());
    });
}

/// The larger translator leaves least room on the card, and fits an 8GB one
/// only where the voice was put down first.
#[test]
#[ignore = "needs the voice and the 1.7B translator fetched, and a free GPU"]
fn the_thread_swaps_with_the_larger_translator() {
    on_the_card("the_thread_swaps_with_the_larger_translator", || {
        speaking_and_translating_take_turns(larger_translator_checkpoints());
    });
}

fn speaking_and_translating_take_turns(checkpoints: Checkpoints) {
    let page = long_page();
    let long: Vec<String> = page.iter().take(2).cloned().collect();
    let (mut speech, synthesis, _) = loaded_from(checkpoints, false, 8);

    speaks(&mut speech, &long, "before the translation");
    let rows = speech.ask(Batch::Translate(page)).len();
    assert!(rows > 0, "no row of the page was asked for");
    for _ in 0..rows {
        let Ok(Reply::Translated(sentence, english)) = await_reply(&speech) else {
            panic!("a row of the translation went unanswered");
        };
        assert!(english.is_ok(), "{english:?}");
        speech.outstanding.remove(&sentence);
    }
    speaks(&mut speech, &long, "after the translation");

    synthesis.stop();
}

/// Speaks `sentences` and holds every row to being audible, saying
/// which pass it was if one is not.
///
/// What the app's own systems do with a reply is done here by hand: a
/// row is struck off what the batch owes as it comes back, since
/// nothing is asked while the thread is still owed anything.
fn speaks(speech: &mut Speech, sentences: &[String], when: &str) {
    let asked = speech.ask(Batch::Speak(sentences.to_vec()));
    assert_eq!(asked.len(), sentences.len(), "{when}");
    for _ in 0..asked.len() {
        match await_reply(speech) {
            Ok(Reply::Spoke(sentence, Ok(spoken))) => {
                assert_speaks(&spoken, LONG_SENTENCE_SECONDS);
                speech.outstanding.remove(&sentence);
            }
            Ok(Reply::Spoke(_, Err(why))) => panic!("{when}: a row failed: {why}"),
            Ok(Reply::Abandoned(why)) => panic!("{when}: the batch was abandoned: {why}"),
            Ok(Reply::Lost(why)) => panic!("{when}: the voice was lost: {why}"),
            _ => panic!("{when}: a row went unanswered"),
        }
    }
}

/// Picking voices back and forth: each thread is put down and the next
/// started in one process, the translator read onto the card beside the
/// CPU voices, and Qwen3 still fits every time it comes round again. A
/// thread's pools outlive it unless they are emptied, which left the
/// third Qwen3 out of memory and reading as loaded.
#[test]
#[ignore = "needs every voice and the translator fetched, and a graphics device"]
fn switching_voices_leaves_the_card_free_for_the_next_on_the_gpu() {
    on_the_card(
        "switching_voices_leaves_the_card_free_for_the_next_on_the_gpu",
        switching_voices_leaves_the_card_free,
    );
}

fn switching_voices_leaves_the_card_free() {
    use crate::client::voice::HeldThread;
    let held = HeldThread::default();
    let voices = [
        VoiceKind::Kokoro,
        VoiceKind::Qwen3,
        VoiceKind::PrimeTts,
        VoiceKind::Qwen3,
        VoiceKind::Kokoro,
        VoiceKind::Qwen3,
    ];
    for voice in voices {
        let checkpoints = fixture_checkpoints(voice, voice.default_speaker());
        let respawned = Speech::respawn(&held, checkpoints, fixture_reader(), false, None);
        let mut speech = respawned.unwrap_or_else(|why| panic!("{voice:?}: {why}"));
        assert!(
            matches!(await_reply(&speech), Ok(Reply::Loaded(Ok(24_000)))),
            "{voice:?} loads"
        );
        speech.state = VoiceState::Ready;
        speech.ask(Batch::Speak(vec!["今天天氣很好。".to_owned()]));
        let Ok(Reply::Spoke(_, spoken)) = await_reply(&speech) else {
            panic!("{voice:?} answers");
        };
        assert_speaks(&spoken.expect("it speaks"), SHORT_SENTENCE_SECONDS);
        if voice.reads_one_at_a_time() {
            speech.outstanding.clear();
            speech.ask(Batch::Translate(vec!["今天天氣很好。".to_owned()]));
            assert!(
                matches!(await_reply(&speech), Ok(Reply::Translated(_, Ok(_)))),
                "{voice:?}'s translator answers"
            );
        }
    }
    held.stop();
}

/// What the card's pools hold, read without emptying them.
fn reserved_on_the_card() -> u64 {
    crate::client::device::graphics()
        .expect("the graphics device opens")
        .0
        .memory_pool_usage()
        .map_or(0, |usage| usage.bytes_reserved)
}

/// Bytes the card's pools may move by across the samples, against the
/// gigabytes a GPU stream left behind would take.
const SAMPLES_SLACK: u64 = 64 * 1024 * 1024;

/// The voice picker's samples of another voice come from a thread on the
/// CPU beside a loaded Qwen3, started and stopped again and again: none of
/// them opens a stream on the card, so its pools stay where Qwen3 left
/// them, and Qwen3 still speaks after.
#[test]
#[ignore = "needs every voice fetched, and a graphics device"]
fn samples_beside_a_loaded_qwen3_leave_the_card_alone_on_the_gpu() {
    on_the_card(
        "samples_beside_a_loaded_qwen3_leave_the_card_alone_on_the_gpu",
        samples_beside_a_loaded_qwen3_leave_the_card_alone,
    );
}

fn samples_beside_a_loaded_qwen3_leave_the_card_alone() {
    let (mut qwen3, resident) = Speech::spawn(qwen3_checkpoints(), fixture_reader(), false, None);
    assert!(matches!(await_reply(&qwen3), Ok(Reply::Loaded(Ok(_)))));
    qwen3.state = VoiceState::Ready;
    let before = reserved_on_the_card();
    for voice in [VoiceKind::Kokoro, VoiceKind::PrimeTts, VoiceKind::Kokoro] {
        let checkpoints = Checkpoints {
            translator: None,
            ..fixture_checkpoints(voice, voice.default_speaker())
        };
        let (mut beside, thread) = Speech::spawn(checkpoints, fixture_reader(), true, None);
        assert!(matches!(await_reply(&beside), Ok(Reply::Loaded(Ok(_)))));
        beside.state = VoiceState::Ready;
        let speaker = voice.speakers()[1].name;
        assert!(beside.ask_sample(speaker), "{voice:?} takes the sample");
        let Ok(Reply::Spoke(_, spoken)) = await_reply(&beside) else {
            panic!("{voice:?} answers");
        };
        assert_speaks(&spoken.expect("it speaks"), SHORT_SENTENCE_SECONDS);
        thread.stop();
    }
    let after = reserved_on_the_card();
    assert!(
        after.abs_diff(before) <= SAMPLES_SLACK,
        "the pools moved from {before} to {after} bytes"
    );
    qwen3.ask(Batch::Speak(vec!["今天天氣很好。".to_owned()]));
    assert!(matches!(await_reply(&qwen3), Ok(Reply::Spoke(_, Ok(_)))));
    resident.stop();
}

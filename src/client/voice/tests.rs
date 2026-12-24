//! What the voice makes of the thread's replies, row by row.

use std::time::Duration;

use super::{
    Checkpoints, MODEL_CONFIG, Reply, Request, Speech, TranslatorState, VoiceKind, VoiceState,
};
use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::fixtures::{fixture_reader, long_page, temp_dir};
use crate::common::batch::{Batch, affordable};

/// A batch of sentences to read aloud, which is what most of these ask
/// for.
fn speak(sentences: &[&str]) -> Batch {
    Batch::Speak(sentences.iter().map(|said| (*said).to_owned()).collect())
}

#[test]
fn a_sentence_is_refused_while_the_voice_is_still_loading() {
    let (mut speech, double) = Speech::doubled(2);

    speech.ask(speak(&["你好"]));

    assert!(speech.is_idle(), "it asked a voice that has none");
    assert!(double.asked().is_none(), "and asked it out loud");
}

#[test]
fn a_loaded_voice_takes_one_batch_at_a_time() {
    let (mut speech, double) = Speech::doubled(2);
    speech.state = VoiceState::Ready;

    speech.ask(speak(&["你好", "世界"]));
    speech.ask(speak(&["再見"]));

    assert_eq!(speech.outstanding.len(), 2, "the later batch cut in");
    assert_eq!(double.asked(), Some(speak(&["你好", "世界"])));
    assert!(double.asked().is_none(), "the later batch was sent too");
}

/// A batch is answered row by row, so one sentence coming back leaves
/// the rest of the batch outstanding.
#[test]
fn a_batch_is_only_done_when_every_row_has_answered() {
    let (mut speech, double) = Speech::doubled(2);
    speech.state = VoiceState::Ready;

    speech.ask(speak(&["你好", "世界"]));
    double.spoke("你好", 0.5);
    let (replies, _) = speech.drain();
    for reply in replies {
        if let Reply::Spoke(sentence, _) = reply {
            speech.outstanding.remove(&sentence);
        }
    }

    assert!(!speech.is_idle(), "one row answered for the whole batch");
    assert_eq!(speech.outstanding.len(), 1);
}

/// What a reader asks for is what the device is given: the trim is on
/// the way in, so the rule holds wherever the batch was composed rather
/// than being one the caller is trusted to have applied.
#[test]
fn a_batch_reaching_the_thread_is_already_within_the_budget() {
    const ROWS: usize = 8;
    let (mut speech, double) = Speech::doubled(ROWS);
    speech.state = VoiceState::Ready;
    let page = long_page();

    speech.ask(Batch::Speak(page.clone()));

    let asked = double.asked_for().expect("the thread was asked");
    assert_eq!(asked.len(), affordable(&page, ROWS));
    assert!(asked.len() < page.len(), "the page went in one pass");
    assert_eq!(speech.outstanding.len(), asked.len(), "an unasked sentence");
}

/// Kokoro reads one sentence a request, and the translator beside
/// it keeps the width it would have had beside the Qwen3 voice.
#[test]
fn a_voice_that_speaks_one_at_a_time_leaves_the_translator_its_width() {
    const ROWS: usize = 8;
    let (speech, double) = Speech::doubled(ROWS);
    let mut speech = speech.speaking(1);
    speech.state = VoiceState::Ready;
    let rows: Vec<String> = ["今天天氣很好。", "你好世界。", "再見。"]
        .map(str::to_owned)
        .to_vec();

    speech.ask(Batch::Speak(rows.clone()));
    assert_eq!(double.asked_for().map(|asked| asked.len()), Some(1));
    speech.outstanding.clear();

    speech.ask(Batch::Translate(rows));
    assert_eq!(double.asked_for().map(|asked| asked.len()), Some(3));
}

/// A thread moved off a chip it is kept from takes a CPU session's width,
/// and the reader is told why it is slower, once: a voice switched to later
/// is moved again, and says nothing.
///
/// The one test to send `OnCpu`, since whether the reader was told is the
/// process's.
#[test]
fn a_thread_moved_to_the_cpu_asks_as_narrowly_as_one_started_there() {
    let (mut speech, double) = Speech::doubled(8);
    double.loaded(24_000);
    double.on_cpu(1);
    let mut clips = crate::client::cache::ClipCache::on_disk(None, "voice".to_owned());
    let mut translations =
        crate::client::cache::TranslationCache::on_disk(None, "translator".to_owned());

    speech.keep(speech.take_replies(), &mut clips, &mut translations);
    // Taken before the next ask, which clears it, as the queue takes it.
    let trouble = speech.take_trouble().expect("the reader is told");
    speech.ask(speak(&["你好", "世界", "再見"]));

    assert_eq!(double.asked_for().map(|asked| asked.len()), Some(1));
    assert_eq!(
        speech.batch, 1,
        "a translation is still asked eight rows wide"
    );
    // Either locale, since another test may set the process's own.
    let told = ["en", "zh-Hant"].map(|locale| rust_i18n::t!("device.chip-on-cpu", locale = locale));
    assert!(told.iter().any(|said| *said == trouble), "{trouble}");

    double.on_cpu(1);
    speech.keep(speech.take_replies(), &mut clips, &mut translations);
    assert!(speech.take_trouble().is_none(), "the reader was told twice");
}

/// The speaker rides on the request, so another of the model's speakers
/// is asked for without reading the voice again.
#[test]
fn a_request_is_read_as_whoever_the_voice_reads_as_now() {
    let (mut speech, double) = Speech::doubled(2);
    speech.state = VoiceState::Ready;

    speech.ask(speak(&["你好"]));
    speech.outstanding.clear();
    speech.read_as("serena".to_owned());
    speech.ask(speak(&["再見"]));

    let speakers =
        [double.request(), double.request()].map(|asked| asked.map(|asked| asked.speaker));
    let first = crate::common::voice::DEFAULT_SPEAKER.to_owned();
    assert_eq!(speakers, [Some(first), Some("serena".to_owned())]);
}

/// A pass asked in the last speaker's voice answers in it, and a clip of
/// it kept as the new speaker's would be heard for good.
#[test]
fn a_clip_in_a_speaker_no_longer_read_as_is_not_kept() {
    let (mut speech, double) = Speech::doubled(2);
    let mut clips = crate::client::cache::ClipCache::on_disk(None, "voice".to_owned());
    let mut translations =
        crate::client::cache::TranslationCache::on_disk(None, "translator".to_owned());
    speech.state = VoiceState::Ready;

    speech.ask(speak(&["你好", "世界"]));
    double.spoke("你好", 0.5);
    let kept = speech.keep(speech.take_replies(), &mut clips, &mut translations);
    speech.read_as("serena".to_owned());
    double.spoke("世界", 0.5);
    let stale = speech.keep(speech.take_replies(), &mut clips, &mut translations);

    assert!(kept.clips && clips.holds("你好"));
    assert!(!stale.clips && !clips.holds("世界"));
    assert!(speech.is_idle(), "the stale row still counts as answered");
}

/// A sample, even of the speaker reading, is handed over apart from the
/// reading's clips, and the next pass of the reading is kept as before.
#[test]
fn a_sample_is_kept_apart_from_the_reading() {
    let (mut speech, double) = Speech::doubled(2);
    let mut clips = crate::client::cache::ClipCache::on_disk(None, "voice".to_owned());
    let mut translations =
        crate::client::cache::TranslationCache::on_disk(None, "translator".to_owned());
    speech.state = VoiceState::Ready;

    assert!(speech.ask_sample("serena"));
    let asked = double.request().expect("the sample was asked");
    assert_eq!(asked.speaker, "serena");
    double.spoke(super::SAMPLE, 0.5);
    let sampled = speech.keep(speech.take_replies(), &mut clips, &mut translations);
    assert!(!sampled.clips && !clips.holds(super::SAMPLE));
    let taken = speech.take_samples();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].0, "serena");

    speech.ask(speak(&["你好"]));
    double.spoke("你好", 0.5);
    let kept = speech.keep(speech.take_replies(), &mut clips, &mut translations);
    assert!(kept.clips && clips.holds("你好"));
    assert!(speech.take_samples().is_empty());
}

/// Whether there is a translator is looked for as a thread starts, so one
/// fetched since the session began is there for the next thread.
#[test]
fn a_thread_started_after_the_translator_arrived_finds_it() {
    let dir = temp_dir("translator-arrives");
    let checkpoints = Checkpoints {
        voice: VoiceKind::Kokoro,
        models: dir.join("no-voice"),
        speaker: VoiceKind::Kokoro.default_speaker().to_owned(),
        translator: Some(dir.clone()),
    };
    let found = || {
        let (speech, thread) = Speech::spawn(checkpoints.clone(), fixture_reader(), true, None);
        thread.stop();
        speech.translator().clone()
    };

    assert_eq!(found(), TranslatorState::Absent);
    std::fs::create_dir_all(&dir).expect("the directory");
    std::fs::write(dir.join(MODEL_CONFIG), b"{}").expect("the translator's file");
    assert_eq!(found(), TranslatorState::Usable);
    let _ = std::fs::remove_dir_all(dir);
}

/// A reader built again rides on the next request alone, the last of
/// several handed before it winning.
#[test]
fn a_reader_built_again_rides_on_the_next_request() {
    let (mut speech, double) = Speech::doubled(2);
    speech.state = VoiceState::Ready;
    let (first, last) = (fixture_reader(), fixture_reader());

    speech.reread(first);
    speech.reread(std::sync::Arc::clone(&last));
    speech.ask(speak(&["你好"]));
    speech.outstanding.clear();
    speech.ask(speak(&["再見"]));

    let handed = double.request().and_then(|asked| asked.reader);
    let handed = handed.expect("the next request carried the reader");
    assert!(std::sync::Arc::ptr_eq(&handed, &last));
    let again = double.request().expect("the second was asked");
    assert!(again.reader.is_none(), "the reader rode again");
}

fn translate(sentence: &str) -> Batch {
    Batch::Translate(vec![sentence.to_owned()])
}

/// Keeps what the thread has said, as a frontend does each frame.
fn keep_replies(speech: &mut Speech) {
    let taken = speech.take_replies();
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let mut translations = TranslationCache::on_disk(None, "translator".to_owned());
    speech.keep(taken, &mut clips, &mut translations);
}

/// A voice that would not load leaves the thread translating, so the
/// translator stays usable and is still asked.
#[test]
fn a_voice_that_would_not_load_leaves_the_translator_asked() {
    let (mut speech, double) = Speech::doubled(2);
    double.failed("沒有聲音");
    keep_replies(&mut speech);

    assert!(matches!(speech.state(), VoiceState::Failed(_)));
    assert_eq!(speech.translator(), &TranslatorState::Usable);
    assert!(speech.is_serving(), "the thread reads as gone");
    speech.ask(translate("今天天氣很好。"));
    assert!(
        matches!(double.asked(), Some(Batch::Translate(_))),
        "the translation was not asked"
    );
}

/// The thread going after its voice failed takes the translator with it,
/// and the voice keeps the reason it failed with.
#[test]
fn a_thread_gone_after_its_voice_failed_takes_the_translator() {
    let (mut speech, double) = Speech::doubled(2);
    double.failed("沒有聲音");
    drop(double);
    keep_replies(&mut speech);

    assert!(matches!(speech.translator(), TranslatorState::Failed(_)));
    assert!(matches!(speech.state(), VoiceState::Failed(why) if why == "沒有聲音"));
    assert!(!speech.is_serving());
    assert!(speech.take_replies().is_empty(), "the loss is news again");
}

/// The thread itself, with no files for either model: the voice fails to
/// load, a sentence is refused, and the translator is still read when one
/// is asked for, which is what says the thread went on serving.
#[test]
fn a_thread_whose_voice_would_not_load_still_reads_the_translator() {
    let dir = temp_dir("voice-lost-translator-kept");
    let speaker = VoiceKind::Kokoro.default_speaker().to_owned();
    let checkpoints = Checkpoints {
        voice: VoiceKind::Kokoro,
        models: dir.join("no-voice"),
        speaker: speaker.clone(),
        translator: Some(dir.join("no-translator")),
    };
    let (speech, thread) = Speech::spawn(checkpoints, fixture_reader(), true, None);
    let next = || {
        let replies = speech.replies.lock().expect("the reply lock");
        replies
            .recv_timeout(Duration::from_mins(1))
            .expect("the thread answers")
    };
    let ask = |batch| {
        let speaker = speaker.clone();
        let request = Request {
            speaker,
            batch,
            reader: None,
        };
        speech.requests.send(request).expect("the thread listens");
    };

    assert!(matches!(next(), Reply::Loaded(Err(_))));
    ask(speak(&["你好"]));
    assert!(
        matches!(next(), Reply::Abandoned(_)),
        "the sentence was read"
    );
    ask(translate("今天天氣很好。"));
    assert!(
        matches!(next(), Reply::TranslatorLost(_)),
        "the translator was not looked for"
    );
    thread.stop();
}

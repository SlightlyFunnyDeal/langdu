//! The thread itself: the model it is holding, the device, and one pass.
//!
//! One model is resident at a time and the request says which is wanted,
//! so a batch of the other kind is a read between passes. Which model is
//! held is [`resident`] beside this; what a translation pass does is
//! [`translating`]. The voices that need no GPU are [`kokoro`]'s and
//! [`primetts`]'s, held beside the resident model rather than in it,
//! which then only ever holds the translator, and asked for a sentence
//! [`in_turn`]. What it answers with is [`serving`]'s, and how a failure is
//! said is [`wording`]'s.

mod in_turn;
pub(in crate::client::voice) mod kokoro;
mod primetts;
pub(in crate::client::voice) mod resident;
pub(in crate::client::voice) mod serving;
#[cfg(test)]
mod tests;
mod translating;
mod wording;

use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, SendError};
use web_time::{Duration, Instant};

use crate::reader::Reader;
use crate::tts::{SpeechOptions, Voice};
use burn::prelude::{Device, Tensor};

use crate::client::device::{device_trouble, forget_device_trouble, lost_message};
use crate::client::voice::serve::kokoro::KokoroVoice;
pub use crate::client::voice::serve::primetts::PrimeVoice;
use crate::client::voice::serve::resident::Resident;
pub use crate::client::voice::serve::serving::Serving;
pub use crate::client::voice::serve::wording::unspeakable;
use crate::client::voice::serve::wording::{failed_pass, not_a_speaker};
use crate::client::voice::{Checkpoints, Reply, Request, Signals, VoiceKind};
use crate::client::wake::Waking;
use crate::common::batch::{Batch, longest_row};
use crate::common::clip::{Mark, Spoken};
use rust_i18n::t;

/// How long an idle thread waits on the channel before looking at whether
/// it has been asked to stop. Short enough not to be felt at quit, long
/// enough that a thread with nothing to do is asleep.
const IDLE_POLL: Duration = Duration::from_millis(100);

/// What a pass's log line gives as its `kind`, which the log is searched by:
/// a pass that spoke, and one that translated.
const SPEAKING: &str = "speak";
const TRANSLATING: &str = "translate";

/// The thread itself: read the voice, then answer for one batch at a time
/// until the app lets go of the channel.
///
/// A row is sent on as its own turn ends rather than when the batch
/// drains, so the sentence a reader is waiting for arrives at roughly what
/// it would have cost alone even when seven others are being answered with
/// it.
///
/// The voice is read here rather than on the first request because a
/// reader presses play long before a checkpoint finishes loading and the
/// screen has to say so; the translator is read when something first
/// asks for one, since a reader who never translates should not wait for a
/// model to be swapped in and straight back out.
pub fn serve(device: Device, reader: Arc<Reader>, serving: &Serving<'_>) {
    let mut resident = Resident::new(device);
    let Some(mut speaker) = opened(&mut resident, reader, serving) else {
        return;
    };

    let mut spoiled = 0;
    loop {
        let mut request = match serving.inbox.recv_timeout(IDLE_POLL) {
            Ok(request) => request,
            Err(RecvTimeoutError::Timeout) if !serving.signals.is_hanging_up() => continue,
            Err(_) => return,
        };
        if let Some(reader) = request.reader.take() {
            speaker.reread(reader);
        }
        let shape = asked_for(&request.batch);
        match run(&mut resident, &speaker, request, serving) {
            Pass::HungUp => return,
            Pass::Ran | Pass::Cancelled => spoiled = 0,
            Pass::Spoiled => {
                spoiled += 1;
                if spoiled == SPOILED_PASSES {
                    let voice = serving.checkpoints.voice;
                    let lost = lost_message(shape.rows, shape.longest, voice);
                    let _ = serving.outbox.send(Reply::Lost(lost));
                    return;
                }
            }
        }
    }
}

/// Which voice speaks: the resident model's, one held beside it, or none,
/// the voice having failed to load for the reason kept, which leaves the
/// thread translating.
enum Speaker {
    Resident,
    Kokoro(Box<KokoroVoice>),
    Prime(Box<PrimeVoice>),
    Lost(String),
}

impl Speaker {
    /// Reads its sentences through `reader` from now on. The resident model
    /// reads none through a dictionary.
    fn reread(&mut self, reader: Arc<Reader>) {
        match self {
            Self::Kokoro(voice) => voice.reader = reader,
            Self::Prime(voice) => voice.reader = reader,
            Self::Resident | Self::Lost(_) => {}
        }
    }
}

/// Reads the voice and says how it went, answering with the one that
/// speaks - or with why none does - if the thread has anyone left to answer
/// to.
///
/// A voice speaking at a rate no clip could be kept at fails here rather
/// than a sentence at a time, since every clip it made would be thrown
/// away.
fn opened(resident: &mut Resident, reader: Arc<Reader>, serving: &Serving<'_>) -> Option<Speaker> {
    let Serving {
        checkpoints,
        outbox,
        signals,
        ..
    } = serving;
    let read = Instant::now();
    let loaded = match checkpoints.voice {
        VoiceKind::Qwen3 => resident.voice(checkpoints, signals).and_then(|voice| {
            speaks_as(voice, &checkpoints.speaker)?;
            if crate::common::clip::opus::encodes(voice.sample_rate()) {
                Ok((Speaker::Resident, voice.sample_rate()))
            } else {
                // Checked once, where the checkpoint says what it speaks at:
                // a voice whose every clip would be thrown away failed to load.
                Err(t!("voice.rate-unkeepable").into_owned())
            }
        }),
        VoiceKind::Kokoro => KokoroVoice::open(checkpoints, reader)
            .map(|voice| (Speaker::Kokoro(Box::new(voice)), KokoroVoice::RATE)),
        VoiceKind::PrimeTts => PrimeVoice::open(checkpoints, reader)
            .map(|voice| (Speaker::Prime(Box::new(voice)), PrimeVoice::RATE)),
    };
    match loaded {
        Ok((speaker, rate)) => {
            tracing::info!(
                voice = ?checkpoints.voice,
                checkpoint = %checkpoints.models.display(),
                speaker = %checkpoints.speaker,
                rate,
                threads = rayon::current_num_threads(),
                seconds = read.elapsed().as_secs_f32(),
                "the voice was read"
            );
            outbox.send(Reply::Loaded(Ok(rate))).ok().map(|()| speaker)
        }
        Err(why) => {
            tracing::warn!(why, "the voice would not read");
            outbox
                .send(Reply::Loaded(Err(why.clone())))
                .ok()
                .map(|()| Speaker::Lost(why))
        }
    }
}

/// Answers one batch with whichever model it asks for, reading that model
/// in if the last pass was of the other kind.
///
/// A model that will not read is the end of that kind of work rather than
/// of the thread: a translator that is missing or unreadable leaves the
/// voice speaking, and the queue is told which it has lost. A voice that
/// failed its opening read refuses every sentence and leaves the
/// translator to be read as before.
fn run(
    resident: &mut Resident,
    speaker: &Speaker,
    request: Request,
    serving: &Serving<'_>,
) -> Pass {
    let Serving {
        checkpoints,
        options,
        outbox,
        signals,
        ..
    } = serving;
    let Request {
        speaker: reading_as,
        batch,
        ..
    } = request;
    match batch {
        Batch::Speak(sentences) => match speaker {
            Speaker::Lost(why) => lost(outbox.send(Reply::Abandoned(why.clone()))),
            Speaker::Kokoro(voice) => match voice.speaker(&reading_as) {
                Ok(number) => {
                    in_turn::answer(|said| voice.say(said, number), sentences, outbox, signals)
                }
                Err(why) => lost(outbox.send(Reply::Abandoned(why))),
            },
            Speaker::Prime(voice) => match PrimeVoice::speaker(&reading_as) {
                Ok(number) => {
                    in_turn::answer(|said| voice.say(said, number), sentences, outbox, signals)
                }
                Err(why) => lost(outbox.send(Reply::Abandoned(why))),
            },
            Speaker::Resident => match resident.voice(checkpoints, signals) {
                Ok(voice) => match speaks_as(voice, &reading_as) {
                    Ok(()) => {
                        let options = SpeechOptions {
                            speaker: Some(reading_as),
                            ..options.clone()
                        };
                        answer(voice, &sentences, &options, outbox, signals)
                    }
                    Err(why) => lost(outbox.send(Reply::Abandoned(why))),
                },
                Err(why) => lost(outbox.send(Reply::Lost(why))),
            },
        },
        Batch::Translate(_) | Batch::Retranslate(_) => {
            match resident.translator(checkpoints, signals) {
                Ok(translator) => translating::answer(translator, &batch, outbox, signals),
                Err(why) => lost(outbox.send(Reply::TranslatorLost(why))),
            }
        }
    }
}

/// Whether the resident voice speaks as `spelled`, asked of the checkpoint,
/// since one named in the settings may have speakers of its own.
///
/// # Errors
///
/// It is not one of the checkpoint's speakers.
fn speaks_as(voice: &Voice, spelled: &str) -> Result<(), String> {
    if voice.speakers().any(|known| known == spelled) {
        Ok(())
    } else {
        Err(not_a_speaker(spelled, voice.speakers()))
    }
}

/// What a model that would not read leaves the thread in: still serving,
/// unless there is nobody left listening.
fn lost(told: Result<(), SendError<Reply>>) -> Pass {
    match told {
        Ok(()) => Pass::Ran,
        Err(_) => Pass::HungUp,
    }
}

/// What a pass that has run its rows leaves behind, whichever model ran it.
///
/// One home for the rule rather than one per kind of pass, because what it
/// says is subtle and easy to spell two ways: a pass the app gave up on is
/// not one that failed - what it handed over stands, and the model is good
/// for the next request - and a pass the device spoiled is neither, being
/// what the two-in-a-row count is kept for.
pub(super) fn settled(
    outcome: Result<(), crate::tts::Error>,
    kept: bool,
    outbox: &Waking<Reply>,
    signals: &Signals,
) -> Pass {
    let cancelled = signals.is_abandoned();
    let kept = kept
        & match (outcome, cancelled) {
            (Err(error), false) => outbox.send(Reply::Abandoned(failed_pass(&error))).is_ok(),
            (_, true) => outbox.send(Reply::Cancelled).is_ok(),
            (Ok(()), false) => true,
        };
    if !kept {
        return Pass::HungUp;
    }
    if cancelled {
        return Pass::Cancelled;
    }
    if device_trouble().is_some() {
        Pass::Spoiled
    } else {
        Pass::Ran
    }
}

/// What a pass on the resident model forgets at its start: the device's own
/// complaint, and the flag about the pass in flight when it was raised.
pub(super) fn opening(signals: &Signals) {
    forget_device_trouble();
    signals.take_abandonment();
}

/// What a pass was asked for, which is what a refusal names.
///
/// Read off the batch before it runs rather than carried back out of it: a
/// device failure is only diagnosable beside the shape of the pass that
/// provoked it, and the width is what the budget bounds where the length
/// is what a card runs out under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    /// Sentences the pass carried.
    rows: usize,
    /// Characters in its longest, which decides what every row costs.
    longest: usize,
}

/// What one pass of either kind was asked for.
fn asked_for(batch: &Batch) -> Shape {
    let sentences = batch.sentences();
    let rows: Vec<&str> = sentences.iter().map(String::as_str).collect();
    Shape {
        rows: rows.len(),
        longest: longest_row(&rows),
    }
}

/// What one pass left behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pass {
    /// It ran, and the app is still listening.
    Ran,
    /// The app gave up on it, which says nothing about the device.
    Cancelled,
    /// The device failed under it, so nothing it produced is trusted.
    Spoiled,
    /// The app let go of the channel.
    HungUp,
}

/// Passes the device may spoil in a row before the voice gives up on it.
///
/// One is not proof of anything: the driver raises its failure for an
/// allocation the pools then satisfy another way, and a pass that peaked
/// well inside the card has been seen to raise it and go on to speak. What
/// exhaustion looks like is the next pass failing too, however small it is,
/// since the pools do not hand back what the last one took.
const SPOILED_PASSES: usize = 2;

/// What a voice whose files are missing is told to run, after the path.
fn fetch_it() -> String {
    t!("voice.fetch-it").into_owned()
}

/// One of the files a voice held beside the resident model is read from.
///
/// # Errors
///
/// It is not where the checkpoints name it, said with what fetches it, or
/// it is there and would not read, said with why.
fn voice_file(checkpoints: &Checkpoints, name: &str) -> Result<Vec<u8>, String> {
    let file = checkpoints.models.join(name);
    std::fs::read(&file).map_err(|error| {
        let (path, fetch) = (file.display(), fetch_it());
        if error.kind() == std::io::ErrorKind::NotFound {
            let voice = checkpoints.voice.name();
            t!(
                "voice.model-missing",
                path = path,
                fetch = fetch,
                voice = voice
            )
        } else {
            t!(
                "voice.file-unreadable",
                path = path,
                error = error,
                fetch = fetch
            )
        }
        .into_owned()
    })
}

/// Several of a voice's files of one kind, in the order named.
fn voice_files(checkpoints: &Checkpoints, names: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    names
        .iter()
        .map(|name| voice_file(checkpoints, name))
        .collect()
}

/// Files as a library takes several of a kind.
fn slices(files: &[Vec<u8>]) -> Vec<&[u8]> {
    files.iter().map(Vec::as_slice).collect()
}

/// What a sentence the codec refuses is reported as. The rate is settled
/// at load, so nothing in tree produces one - but a clip that cannot be
/// kept is a sentence to say so about rather than one to store as
/// something nothing will play.
fn unencodable() -> String {
    t!("voice.unencodable").into_owned()
}

/// Where a voice that knows how long it held each symbol left each word of
/// a sentence, `leaves` being samples at `rate`: as a clip keeps it, each
/// word's end in the sentence, and the moment it was left at.
fn marks(spans: &[Range<usize>], leaves: &[usize], rate: u32) -> Vec<Mark> {
    let samples_a_milli = rate as usize / 1000;
    spans
        .iter()
        .zip(leaves)
        .map(|(span, leaves)| Mark {
            byte: span.end as u32,
            millis: (leaves / samples_a_milli) as u32,
        })
        .collect()
}

/// Speaks one batch, sending each row on as its own utterance ends.
///
/// A row spoken after the device failed is reported rather than kept: what
/// a failed allocation produces is silence, which is indistinguishable from
/// a quiet sentence once it is in the cache.
fn answer(
    voice: &Voice,
    sentences: &[String],
    options: &SpeechOptions,
    outbox: &Waking<Reply>,
    signals: &Signals,
) -> Pass {
    let texts: Vec<&str> = sentences.iter().map(String::as_str).collect();
    let mut kept = true;
    opening(signals);

    let rate = voice.sample_rate();
    let mut frames = 0;
    let began = Instant::now();
    let asked = voice.say_each(
        &texts,
        options,
        |row, audio| {
            // Before the samples are read back: a clip made through a
            // failed allocation is silence, which reads as a good clip.
            let spoken = match device_trouble() {
                Some(why) => Err(why),
                None => audio
                    .map_err(|error| error.to_string())
                    .and_then(samples)
                    .map_err(|why| unspeakable(&sentences[row], why))
                    .and_then(|samples| Spoken::of(&samples, rate).ok_or_else(unencodable)),
            };
            kept &= outbox
                .send(Reply::Spoke(sentences[row].clone(), spoken))
                .is_ok();
        },
        || {
            frames += 1;
            signals.should_carry_on()
        },
    );

    let pass = settled(asked, kept, outbox, signals);
    tracing::info!(
        kind = SPEAKING,
        rows = texts.len(),
        longest = longest_row(&texts),
        cap = texts.iter().map(|text| options.cap(text)).max(),
        frames,
        seconds = began.elapsed().as_secs_f32(),
        outcome = ?pass,
        "a pass ended"
    );
    pass
}

/// Brings the samples back from the device.
///
/// `try_into_data` rather than `into_data`, which panics: a device that has
/// run out of memory is a thing to report, not a thread to lose.
pub(in crate::client::voice) fn samples(audio: Tensor<1>) -> Result<Vec<f32>, String> {
    audio
        .try_into_data()
        .map_err(|error| format!("{error}"))?
        .try_into_vec::<f32>()
        .map_err(|error| format!("{error:?}"))
}

//! The models on a thread of their own, and how a frontend reaches them.
//!
//! One thread owns the device and whichever model is on it, and a frontend
//! reaches it through channels: sentences in, clips and English out. The
//! device is chosen where that thread is spawned. What the thread itself
//! does is `serve` beside this.
//!
//! Both models are asked through the one thread because they do not both
//! fit on a card: never overlapping is a property of there being one
//! thread rather than of a lock anybody has to remember to take.

mod asking;
#[cfg(test)]
mod bench;
#[cfg(test)]
mod double;
mod keeping;
mod kind;
mod samples;
mod serve;
mod speakers;
mod stopping;
mod switching;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::common::batch::Batch;
use crate::common::clip::Spoken;
use crate::reader::Reader;

use crate::client::device::{outlived_here, voice_device};
use crate::client::voice::serve::{Serving, serve};
pub use crate::client::voice::stopping::{Signals, SynthesisThread};
use crate::client::wake;

pub use crate::client::voice::asking::SAMPLE;
#[cfg(test)]
pub use crate::client::voice::double::SpeechDouble;
pub use crate::client::voice::kind::VoiceKind;
pub use crate::client::voice::speakers::{Accent, Sex, Speaker};
pub use crate::client::voice::switching::HeldThread;

/// Sentences one request carries on a GPU, where the models are bound by
/// how long a step takes to dispatch rather than by the arithmetic in it,
/// so a batch of eight costs barely more than one. Measured on the CPU it
/// buys nothing, the arithmetic being the whole cost there, so that reads
/// one sentence at a time instead.
const GPU_BATCH: usize = 8;
const CPU_BATCH: usize = 1;

/// What a checkpoint directory holds that describes the model in it, and
/// so what says there is one there at all.
pub const MODEL_CONFIG: &str = "config.json";

/// Kokoro's weights as the library takes them: what `langdu fetch kokoro`
/// rewrites the published checkpoint as, and what the voice then reads.
pub const KOKORO_WEIGHTS: &str = "model.safetensors";

/// `PrimeTTS`'s weights as the library takes them: what `langdu fetch
/// primetts` rewrites the published ONNX model as.
pub const PRIMETTS_WEIGHTS: &str = "model.safetensors";

/// The checkpoints one thread reads its models from.
///
/// A bundle rather than three arguments because they are one thing - what
/// this session was pointed at - and because the thread carries them for
/// its whole life, reading one or the other back in whenever the kind of
/// work changes.
#[derive(Debug, Clone)]
pub struct Checkpoints {
    /// Which voice reads aloud.
    pub voice: VoiceKind,
    /// The directory holding the voice.
    pub models: PathBuf,
    /// Which of that checkpoint's voices reads aloud.
    pub speaker: String,
    /// The directory the checkpoint that translates is read from, there or
    /// not yet; none for a thread that is never asked to translate.
    pub translator: Option<PathBuf>,
}

impl Checkpoints {
    /// Whether there is a translator to read, by the file that describes it
    /// rather than by the directory alone, so that a reader who fetched only
    /// the voice is not offered one that would fail.
    #[must_use]
    pub fn has_translator(&self) -> bool {
        self.translator
            .as_ref()
            .is_some_and(|dir| dir.join(MODEL_CONFIG).is_file())
    }
}

/// Where the translator stands.
///
/// Three cases rather than four: whether the checkpoint has been read yet
/// is the thread's business, since nothing the reader does differs between
/// a model waiting to be read and one already resident.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslatorState {
    /// No checkpoint was found, so there is nothing to ask.
    Absent,
    /// There is one, and it may be asked.
    Usable,
    /// It would not read; nothing will translate this session.
    Failed(String),
}

impl TranslatorState {
    /// Whether a translation may be asked for at all.
    #[must_use]
    pub const fn is_usable(&self) -> bool {
        matches!(self, Self::Usable)
    }
}

/// Where the voice stands.
#[derive(Debug)]
pub enum VoiceState {
    /// Still reading the checkpoints.
    Loading,
    /// Loaded, and ready to speak.
    Ready,
    /// The load failed; nothing will speak.
    Failed(String),
}

/// One pass asked of the thread, and who it is read as.
///
/// The speaker rides on the request rather than being fixed when the voice
/// is read, so another of the same model's speakers is a request away
/// rather than a reload.
#[derive(Debug, Clone)]
pub struct Request {
    /// Who reads it, as the file and the command line spell them.
    pub speaker: String,
    /// What it asks for.
    pub batch: Batch,
    /// The reader to read through from now on, if the dictionaries
    /// changed since the last request.
    pub reader: Option<Arc<Reader>>,
}

/// What the thread sends back.
pub enum Reply {
    /// The load finished, with the sample rate or the reason it did not.
    Loaded(Result<u32, String>),
    /// The pass was given up on because the app asked for it to be, so
    /// nothing about it is trouble.
    Cancelled,
    /// One sentence of the batch was spoken, or was not. It names itself,
    /// because a batch answers row by row and in whatever order its rows
    /// end.
    Spoke(String, Result<Spoken, String>),
    /// The same, for one sentence of a batch that was being translated.
    Translated(String, Result<String, String>),
    /// The checkpoint that translates would not read, so nothing will be
    /// translated this session. The voice is unaffected.
    TranslatorLost(String),
    /// The batch as a whole could not be met, so whatever has not come back
    /// from it never will.
    Abandoned(String),
    /// The device failed, so this voice will not speak again at all.
    Lost(String),
    /// The graphics device is a chip the models are kept off, so the thread
    /// computes on the CPU, as many rows a request as a CPU session asks.
    OnCpu(usize),
}

/// What the thread said since the last look, and whether it has since let
/// go of the channel.
pub struct Replies {
    replies: Vec<Reply>,
    lost: bool,
}

impl Replies {
    /// Whether there is nothing to keep.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.replies.is_empty() && !self.lost
    }
}

/// The synthesis thread, and what it last said about itself.
pub struct Speech {
    requests: Sender<Request>,
    /// A reader built again from changed dictionaries, which the next
    /// request hands the thread to read through from then on.
    rereading: Option<Arc<Reader>>,
    /// Behind a lock so that the whole is `Sync`, which a receiver is not.
    replies: Mutex<Receiver<Reply>>,
    /// What reaches a pass already in flight.
    signals: Arc<Signals>,
    state: VoiceState,
    /// Whether the thread is gone, which a voice failing to load is not.
    ended: bool,
    /// Where the translator stands, apart from the voice because losing
    /// one leaves the other usable.
    translator: TranslatorState,
    /// The sentences of the batch in flight that have yet to come back,
    /// whichever kind of answer they are owed.
    outstanding: HashSet<String>,
    /// Why the last pass did not speak, until somebody has been told.
    /// Apart from [`VoiceState`] because a pass failing leaves the voice
    /// itself usable.
    trouble: Option<String>,
    /// Sentences one request may carry.
    batch: usize,
    /// Sentences one request to speak may carry, which Kokoro holds to one
    /// where the translator keeps the device's width.
    speaking: usize,
    /// Who the voice reads as now.
    speaker: String,
    /// Who the pass in flight was asked to read as: a clip it answers with
    /// in anyone else's voice is not the reading's.
    asked_as: String,
    /// Whether the pass in flight is a speaker's sample, which is kept
    /// apart from the reading's clips.
    is_sampling: bool,
    /// Samples spoken since the last look, by whom.
    sampled: Vec<(String, Spoken)>,
}

/// The threads the voice is served on, which are the ones burn's CPU
/// backend then computes on, and each one whose panic the reader reads
/// through. There are half as many as logical cores, as a stand-in for the
/// physical ones, which leaves the rest to the interface and playback.
fn computing_pool() -> rayon::ThreadPool {
    let half_the_cores = thread::available_parallelism()
        .map_or(1, |cores| cores.get() / 2)
        .max(1);
    rayon::ThreadPoolBuilder::new()
        .num_threads(half_the_cores)
        .thread_name(|worker| format!("synthesis-{worker}"))
        .start_handler(|_| outlived_here())
        .build()
        .expect("spawning the synthesis threads")
}

impl Speech {
    /// Starts the thread that loads the voice and speaks through it.
    ///
    /// Loading happens there rather than here, so a frontend starts at once
    /// and a missing checkpoint is something it reports rather than waits
    /// on.
    ///
    /// The dictionary goes with it for a voice whose lexicon reads
    /// Simplified words; `on_cpu` is the device of the model the
    /// thread holds, which beside such a voice is only the translator.
    ///
    /// # Panics
    ///
    /// The operating system refuses a thread.
    #[must_use]
    pub fn spawn(
        checkpoints: Checkpoints,
        reader: Arc<Reader>,
        on_cpu: bool,
        batch: Option<usize>,
    ) -> (Self, SynthesisThread) {
        let moved_batch = batch.unwrap_or(CPU_BATCH);
        let batch = batch.unwrap_or(if on_cpu { CPU_BATCH } else { GPU_BATCH });
        let speaking = if checkpoints.voice.reads_one_at_a_time() {
            CPU_BATCH
        } else {
            batch
        };
        let translator = if checkpoints.has_translator() {
            TranslatorState::Usable
        } else {
            TranslatorState::Absent
        };
        let speaker = checkpoints.speaker.clone();
        let (requests, inbox) = channel();
        let (outbox, replies) = wake::channel();
        let signals = Arc::new(Signals::default());
        let served = Arc::clone(&signals);
        let pool = computing_pool();
        let handle = thread::Builder::new()
            .name("synthesis".into())
            .spawn(move || {
                pool.install(move || {
                    let (device, moved) = match voice_device(on_cpu) {
                        Ok(chosen) => chosen,
                        Err(why) => {
                            let _ = outbox.send(Reply::Loaded(Err(why)));
                            return;
                        }
                    };
                    if moved {
                        let _ = outbox.send(Reply::OnCpu(moved_batch));
                    }
                    let serving = Serving::new(&checkpoints, &inbox, &outbox, &served);
                    serve(device, reader, &serving);
                });
            })
            .expect("spawning the synthesis thread");

        (
            Self::around(requests, replies, batch, Arc::clone(&signals))
                .translating(translator)
                .speaking(speaking)
                .reading_as(speaker),
            SynthesisThread::new(signals, handle),
        )
    }

    /// The same, knowing whether there is a checkpoint to translate with.
    fn translating(mut self, translator: TranslatorState) -> Self {
        self.translator = translator;
        self
    }

    /// The same, speaking no more than `rows` sentences a request.
    const fn speaking(mut self, rows: usize) -> Self {
        self.speaking = rows;
        self
    }

    /// The same, reading as `speaker`.
    fn reading_as(mut self, speaker: String) -> Self {
        self.speaker = speaker;
        self
    }

    fn around(
        requests: Sender<Request>,
        replies: Receiver<Reply>,
        batch: usize,
        signals: Arc<Signals>,
    ) -> Self {
        Self {
            requests,
            rereading: None,
            replies: Mutex::new(replies),
            signals,
            state: VoiceState::Loading,
            ended: false,
            translator: TranslatorState::Absent,
            outstanding: HashSet::new(),
            trouble: None,
            batch,
            speaking: batch,
            speaker: crate::common::voice::DEFAULT_SPEAKER.to_owned(),
            asked_as: String::new(),
            is_sampling: false,
            sampled: Vec::new(),
        }
    }

    /// A voice with no thread behind it, and the far ends of its channels
    /// for a test to answer on.
    ///
    /// Its translator is usable, since a test that wants one absent says
    /// so and every other test would otherwise have to.
    #[cfg(test)]
    #[must_use]
    pub fn doubled(batch: usize) -> (Self, SpeechDouble) {
        let (requests, inbox) = channel();
        let (outbox, replies) = channel();
        (
            Self::around(requests, replies, batch, Arc::new(Signals::default()))
                .translating(TranslatorState::Usable),
            SpeechDouble {
                requests: Mutex::new(inbox),
                replies: outbox,
            },
        )
    }

    /// Hands the thread `reader`, built again from changed dictionaries,
    /// with the next request, to read through from then on, its voice kept
    /// loaded. A later one handed before that request replaces it.
    pub fn reread(&mut self, reader: Arc<Reader>) {
        self.rereading = Some(reader);
    }

    /// Where the voice stands.
    pub const fn state(&self) -> &VoiceState {
        &self.state
    }

    /// Says the translator's files are where the thread reads them from,
    /// which it does when something is next translated. A thread that has
    /// ended is told nothing: the next one started looks for them itself.
    pub fn translator_arrived(&mut self) {
        if !self.ended {
            self.translator = TranslatorState::Usable;
        }
    }

    /// Where the translator stands.
    pub const fn translator(&self) -> &TranslatorState {
        &self.translator
    }

    /// Whether the last pass failed with something to say.
    ///
    /// Asked before [`Speech::take_trouble`] rather than folded into it,
    /// so a frontend that tracks changes can look without a mutable borrow.
    pub const fn has_trouble(&self) -> bool {
        self.trouble.is_some()
    }

    /// Takes what the last pass failed with, to be said once.
    ///
    /// Taken rather than read, because it is news: a pass that failed is a
    /// moment, not something a reader could look down and check, and the
    /// job's own row is what keeps the record of it.
    pub const fn take_trouble(&mut self) -> Option<String> {
        self.trouble.take()
    }

    /// Whether it could be asked for a batch now.
    pub fn is_idle(&self) -> bool {
        self.outstanding.is_empty()
    }

    /// Sentences one request may carry.
    pub const fn batch(&self) -> usize {
        self.batch
    }

    /// Who the voice reads as.
    #[must_use]
    #[cfg(test)]
    pub fn speaker(&self) -> &str {
        &self.speaker
    }

    /// Reads as `speaker` from the next pass on, another of the same
    /// model's speakers. What the pass in flight answers with is still in
    /// the last one's voice, so none of it is kept as this one's.
    pub fn read_as(&mut self, speaker: String) {
        self.speaker = speaker;
    }

    /// Everything the thread has said since the last look, and whether it
    /// has since let go of the channel.
    fn drain(&self) -> (Vec<Reply>, bool) {
        let Ok(replies) = self.replies.lock() else {
            return (Vec::new(), false);
        };
        let mut said = Vec::new();
        loop {
            match replies.try_recv() {
                Ok(reply) => said.push(reply),
                Err(TryRecvError::Empty) => return (said, false),
                Err(TryRecvError::Disconnected) => return (said, true),
            }
        }
    }

    /// Gives up on the pass in flight, keeping the voice.
    ///
    /// The thread reads this once a frame rather than between batches, so
    /// a cancel lands in the seconds a reader is waiting rather than at the
    /// end of what they cancelled. What the pass has already handed over is
    /// kept: it is spoken, and a clip belongs in the cache however the pass
    /// that made it ended.
    pub fn abandon_pass(&self) {
        if self.is_idle() {
            return;
        }
        self.signals.abandon();
    }

    /// What the thread has said since the last look, taken without a
    /// mutable borrow, so a frontend that tracks changes sees none on a
    /// frame in which nothing came back.
    ///
    /// A channel let go of is news only until the thread is recorded as
    /// ended, which is the one thing [`Speech::keep`] does with it.
    #[must_use]
    pub fn take_replies(&self) -> Replies {
        let (replies, lost) = self.drain();
        Replies {
            replies,
            lost: lost && !self.ended,
        }
    }
}

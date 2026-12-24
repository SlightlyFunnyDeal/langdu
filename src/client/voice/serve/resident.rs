//! Which model the thread is holding, and the reading that puts one there.
//!
//! One at a time, because they do not both fit: measured on an 8GB card,
//! the voice and the 0.6B translator together leave so little that a pass
//! of two long sentences exhausts the driver and comes back as silence.
//! What one model lets go of is what the next one allocates, so a swap
//! costs the seconds of a read rather than the memory of both.
//!
//! A swap happens between passes and only when the kind of work changes,
//! which is why the queue keeps its own order rather than grouping by
//! kind: a reader watching the board should see it worked top to bottom.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::tts::{
    KeepGoing, ModelConfig, Narrowing, Qwen3Tts, SpeechTokenizer, SpeechTokenizerConfig,
    Translator, Voice, VoiceParts,
};
use burn::prelude::Device;
use rust_i18n::t;

use crate::client::device::{device_trouble, forget_device_trouble};
use crate::client::voice::serve::fetch_it;
use crate::client::voice::serve::wording::unloadable;
use crate::client::voice::stopping::Signals;
use crate::client::voice::{Checkpoints, MODEL_CONFIG};

/// The files a voice is made of, under the directory holding it. What
/// describes the model is [`MODEL_CONFIG`], which is named where a caller
/// can see it too.
pub(in crate::client::voice) const MODEL_WEIGHTS: &str = "model.safetensors";
pub(in crate::client::voice) const SPEECH_CONFIG: &str = "speech_tokenizer/config.json";
pub(in crate::client::voice) const SPEECH_WEIGHTS: &str = "speech_tokenizer/model.safetensors";
pub(in crate::client::voice) const TOKENIZER: &str = "tokenizer.json";

/// What a checkpoint's weights are kept in, however many files it takes.
const SHARD: &str = "safetensors";

/// The model this thread is holding, and the device it computes on.
pub struct Resident {
    held: Held,
    device: Device,
}

/// Which one, if either.
enum Held {
    Nothing,
    Voice(Box<Voice>),
    Translator(Box<Translator>),
}

impl Resident {
    /// Holding nothing yet, on this thread's own device.
    pub const fn new(device: Device) -> Self {
        Self {
            held: Held::Nothing,
            device,
        }
    }

    /// The voice, reading it in if something else is resident.
    ///
    /// # Errors
    ///
    /// The checkpoints are unreadable, do not match their configuration,
    /// the graphics card ran out of memory reading them, or the reader quit
    /// part way through.
    pub fn voice(
        &mut self,
        checkpoints: &Checkpoints,
        signals: &Arc<Signals>,
    ) -> Result<&Voice, String> {
        if !matches!(self.held, Held::Voice(_)) {
            // Let go before reading: what the last one held is what this
            // one allocates, rather than what it has to fit beside.
            self.held = Held::Nothing;
            let voice = self.unspoiled(|| self.read_voice(&checkpoints.models, signals))?;
            self.held = Held::Voice(Box::new(voice));
        }
        match &self.held {
            Held::Voice(voice) => Ok(voice),
            _ => unreachable!("it was just put there"),
        }
    }

    /// The translator, reading it in if something else is resident.
    ///
    /// # Errors
    ///
    /// No checkpoint was named, it is unreadable, it does not match its
    /// configuration, the graphics card ran out of memory reading it, or the
    /// reader quit part way through.
    pub fn translator(
        &mut self,
        checkpoints: &Checkpoints,
        signals: &Arc<Signals>,
    ) -> Result<&Translator, String> {
        if !matches!(self.held, Held::Translator(_)) {
            let dir = checkpoints
                .translator
                .as_deref()
                .ok_or_else(|| t!("voice.no-translator").into_owned())?;
            self.held = Held::Nothing;
            let translator = self.unspoiled(|| self.read_translator(dir, signals))?;
            self.held = Held::Translator(Box::new(translator));
        }
        match &self.held {
            Held::Translator(translator) => Ok(translator),
            _ => unreachable!("it was just put there"),
        }
    }

    /// Reads the checkpoints from `models` into a voice on this thread's
    /// device.
    ///
    /// Gigabytes of it, which is why the signals and the device are read
    /// along the way, down to each tensor as it is widened: a reader who
    /// quits, or a card that runs out, stops the read where it stands.
    ///
    /// One checkpoint is read, loaded, and let go of before the next is
    /// reached for. Reading both first held 2.5GB of files while the larger
    /// of them was being widened onto the device, which was most of this
    /// process's peak.
    fn read_voice(&self, models: &Path, signals: &Arc<Signals>) -> Result<Voice, String> {
        let config = ModelConfig::from_json_bytes(&read(models, MODEL_CONFIG)?)
            .map_err(|error| unloadable(models, &error))?;
        let speech_config = SpeechTokenizerConfig::from_json_bytes(&read(models, SPEECH_CONFIG)?)
            .map_err(|error| unloadable(models, &error))?;
        abandoned(signals)?;

        let keep_going = keep_going(signals);
        let model = Qwen3Tts::load(
            &config,
            read(models, MODEL_WEIGHTS)?,
            Narrowing::for_device(&self.device),
            &keep_going,
            &self.device,
        )
        .map_err(|error| unread(models, &error, signals))?;
        abandoned(signals)?;

        let weights = read(models, SPEECH_WEIGHTS)?;
        let speech = SpeechTokenizer::load(&speech_config, weights, &keep_going, &self.device)
            .map_err(|error| unread(models, &error, signals))?;
        let tokenizer = read(models, TOKENIZER)?;
        let parts = VoiceParts {
            config,
            model,
            speech_config,
            speech,
        };
        Voice::assemble(parts, &tokenizer, &self.device).map_err(|error| unloadable(models, &error))
    }

    /// Runs `read`, judging it by the device as well as by what it returns.
    ///
    /// A card that runs out of memory while a model is widened onto it does
    /// not fail the read: the driver's error reaches our handler for it on
    /// the device's own thread, which only remembers it. Its allocations are
    /// submitted as they come, so the device is caught up first, a failure
    /// to catch up spoiling the read too. Whatever the read made then goes
    /// before the pools are handed back, so the next model does not have
    /// to fit beside it.
    fn unspoiled<T>(&self, read: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        forget_device_trouble();
        let read = read();
        let synced = self
            .device
            .sync()
            .inspect_err(|error| {
                tracing::warn!(?error, "the device would not catch up after a read");
            })
            .is_ok();
        if device_trouble().is_none() && synced {
            return read;
        }
        let why = read
            .err()
            .unwrap_or_else(|| t!("device.load-full").into_owned());
        self.device.memory_cleanup();
        Err(why)
    }

    /// Reads a Qwen3 text checkpoint into a translator, however many files
    /// it arrives in.
    fn read_translator(&self, dir: &Path, signals: &Arc<Signals>) -> Result<Translator, String> {
        let config = read(dir, MODEL_CONFIG)?;
        let tokenizer = read(dir, TOKENIZER)?;
        abandoned(signals)?;

        let mut shards = Shards::over(shards_in(dir)?, signals);
        let keep_going = keep_going(signals);
        let loaded = Translator::load(&config, &mut shards, &tokenizer, &keep_going, &self.device);
        match shards.failed {
            Some(why) => Err(why),
            None => loaded.map_err(|error| unread(dir, &error, signals)),
        }
    }
}

/// Why the read should stop, if it should: the reader quit, or the device
/// failed under it, which leaves nothing the rest of the read is worth.
fn abandoned(signals: &Signals) -> Result<(), String> {
    if signals.is_hanging_up() {
        return Err(t!("voice.abandoned").into_owned());
    }
    match device_trouble() {
        Some(_) => Err(t!("device.load-full").into_owned()),
        None => Ok(()),
    }
}

/// What a loader asks before each tensor: whether [`abandoned`] lets the
/// read go on.
fn keep_going(signals: &Arc<Signals>) -> KeepGoing {
    let signals = Arc::clone(signals);
    Arc::new(move || abandoned(&signals).is_ok())
}

/// What a model that would not load from `dir` is reported as: why the read
/// was stopped, where it was.
fn unread(dir: &Path, error: &crate::tts::Error, signals: &Signals) -> String {
    let stopped = match error {
        crate::tts::Error::Cancelled => abandoned(signals).err(),
        _ => None,
    };
    stopped.unwrap_or_else(|| unloadable(dir, error))
}

/// A checkpoint's weight files, in the order their names sort.
fn shards_in(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut shards: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == SHARD))
        .collect();
    if shards.is_empty() {
        return Err(t!("voice.no-weights", path = dir.display()).into_owned());
    }
    shards.sort();
    Ok(shards)
}

/// A checkpoint's shards, read as the loader asks for them.
///
/// One file is in memory at a time, which is what the larger checkpoint's
/// 3.4GB and 0.6GB need. A read that fails ends the walk and is kept, so
/// that a checkpoint half read is reported as the file that would not open
/// rather than as a model missing its parameters.
struct Shards<'a> {
    paths: std::vec::IntoIter<PathBuf>,
    signals: &'a Signals,
    failed: Option<String>,
}

impl<'a> Shards<'a> {
    fn over(paths: Vec<PathBuf>, signals: &'a Signals) -> Self {
        Self {
            paths: paths.into_iter(),
            signals,
            failed: None,
        }
    }
}

impl Iterator for Shards<'_> {
    type Item = Vec<u8>;

    fn next(&mut self) -> Option<Vec<u8>> {
        if self.failed.is_some() {
            return None;
        }
        if let Err(why) = abandoned(self.signals) {
            self.failed = Some(why);
            return None;
        }
        let path = self.paths.next()?;
        match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                self.failed = Some(format!("{}: {error}", path.display()));
                None
            }
        }
    }
}

fn read(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    let path = dir.join(name);
    std::fs::read(&path).map_err(|error| {
        t!(
            "voice.file-unreadable",
            path = path.display(),
            error = error,
            fetch = fetch_it()
        )
        .into_owned()
    })
}

#[cfg(test)]
mod tests {
    use burn::prelude::Device;
    use rust_i18n::t;

    use super::Resident;
    use crate::client::device::device_trouble;
    use crate::client::fixtures::the_device_runs_out;
    use crate::test_process::in_own_process;

    /// Runs `body` in a process of its own, since what the device said is
    /// kept for the whole process, on a resident on the CPU.
    fn watched(test: &str, body: impl FnOnce(&Resident)) {
        in_own_process(
            &format!("client::voice::serve::resident::tests::{test}"),
            || body(&Resident::new(Device::flex())),
        );
    }

    #[test]
    fn a_read_the_device_spoiled_is_an_error() {
        watched("a_read_the_device_spoiled_is_an_error", |resident| {
            let read = resident.unspoiled(|| {
                the_device_runs_out();
                Ok("a model")
            });
            assert_eq!(read, Err(t!("device.load-full").into_owned()));
        });
    }

    /// The handler keeps what it saw for the whole process, so a failure a
    /// pass left behind is not this read's.
    #[test]
    fn trouble_from_before_a_read_does_not_fail_it() {
        watched("trouble_from_before_a_read_does_not_fail_it", |resident| {
            the_device_runs_out();
            assert!(device_trouble().is_some(), "nothing was left behind");

            assert_eq!(
                resident.unspoiled(|| Ok::<_, String>("a model")),
                Ok("a model")
            );
        });
    }

    /// A read stops where it learns the device failed under it, saying so,
    /// rather than reading on through gigabytes already lost.
    #[test]
    fn a_read_stops_once_the_device_has_failed() {
        watched("a_read_stops_once_the_device_has_failed", |_| {
            let signals = super::Signals::default();
            crate::client::device::forget_device_trouble();
            assert_eq!(super::abandoned(&signals), Ok(()));

            the_device_runs_out();

            assert_eq!(
                super::abandoned(&signals),
                Err(t!("device.load-full").into_owned())
            );
        });
    }

    /// A file that would not open says so, whatever the device did.
    #[test]
    fn a_read_that_failed_keeps_its_own_error() {
        watched("a_read_that_failed_keeps_its_own_error", |resident| {
            let read = resident.unspoiled(|| {
                the_device_runs_out();
                Err::<(), _>("the weights would not open".to_owned())
            });
            assert_eq!(read, Err("the weights would not open".to_owned()));
        });
    }

    /// The 1.7B translator read beside a resident Qwen3 runs an 8GB card out
    /// during the read: our own handler for the driver's errors catches it with
    /// no panic hook installed, and the read stops and says the card is full.
    /// It is meaningless on a card that holds both.
    #[test]
    #[ignore = "needs the voice and the 1.7B translator fetched, and an 8GB graphics card"]
    fn a_card_that_runs_out_during_a_read_is_caught_on_the_gpu() {
        in_own_process(
            "client::voice::serve::resident::tests::a_card_that_runs_out_during_a_read_is_caught_on_the_gpu",
            a_card_that_runs_out_during_a_read_is_caught,
        );
    }

    fn a_card_that_runs_out_during_a_read_is_caught() {
        use std::sync::Arc;

        use crate::client::device::graphics;
        use crate::client::voice::Signals;
        use crate::client::voice::serve::tests::larger_translator_checkpoints;

        let (device, _) = graphics().expect("the graphics device opens");
        let signals = Arc::new(Signals::default());
        let checkpoints = larger_translator_checkpoints();
        let mut voice = Resident::new(device.clone());
        let began = std::time::Instant::now();
        voice
            .voice(&checkpoints, &signals)
            .expect("the voice fits on the card alone");
        println!("the voice was read in {:?}", began.elapsed());

        let began = std::time::Instant::now();
        let read = Resident::new(device.clone())
            .translator(&checkpoints, &signals)
            .map(|_| ());
        println!("the read ended after {:?}: {read:?}", began.elapsed());

        assert!(
            device_trouble().is_some(),
            "the card held both, or the handler never ran"
        );
        assert_eq!(read, Err(t!("device.load-full").into_owned()));
    }
}

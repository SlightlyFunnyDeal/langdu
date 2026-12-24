//! Putting one model's thread down and starting another's, which is what
//! picking a voice of another model does while a session runs.
//!
//! cubecl keeps a memory pool for each thread that computed on the
//! graphics device and never hands one back when its thread ends, so a
//! thread stopped and another started would leave the first one's model
//! on the card. The pools are emptied here, between the two.

use std::sync::{Arc, Mutex, PoisonError};

use crate::reader::Reader;
use rust_i18n::t;

use crate::client::voice::{Checkpoints, Speech, SynthesisThread, VoiceKind};

/// Bytes the graphics device may still hold reserved once its pools are
/// emptied, for Qwen3 to be read in beside them. Emptied, the pools held
/// 165 MiB on the card it was measured on; what one model left there is
/// some 2.4 GB for the translator and 3.7 GB for Qwen3.
const LEFT_OVER: u64 = 512 * 1024 * 1024;

/// The synthesis thread, held where the app can put it down and start
/// another while the process that started it still stops whichever one is
/// running when the app returns.
#[derive(Debug, Clone, Default)]
pub struct HeldThread(Arc<Mutex<Option<SynthesisThread>>>);

impl HeldThread {
    /// Holding `thread`.
    #[must_use]
    pub fn new(thread: SynthesisThread) -> Self {
        Self(Arc::new(Mutex::new(Some(thread))))
    }

    /// Stops the thread it holds, if it holds one, and waits for it to.
    pub fn stop(&self) {
        let held = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(thread) = held {
            thread.stop();
        }
    }

    fn hold(&self, thread: SynthesisThread) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(thread);
    }
}

impl Speech {
    /// Stops the thread `held` holds and starts one for `checkpoints` in its
    /// place, the graphics device emptied of what the last one took first.
    ///
    /// # Errors
    ///
    /// The device kept more than a cleanup should leave, and the voice
    /// wanted is Qwen3, which would not fit beside it. The last thread is
    /// stopped either way.
    pub fn respawn(
        held: &HeldThread,
        checkpoints: Checkpoints,
        reader: Arc<Reader>,
        on_cpu: bool,
        batch: Option<usize>,
    ) -> Result<Self, String> {
        held.stop();
        if !on_cpu {
            let reserved = emptied_device();
            if checkpoints.voice == VoiceKind::Qwen3 && reserved > LEFT_OVER {
                tracing::warn!(reserved, "the device kept what the last voice took");
                return Err(t!("voice.switch-needs-restart").into_owned());
            }
        }
        let (speech, thread) = Self::spawn(checkpoints, reader, on_cpu, batch);
        held.hold(thread);
        Ok(speech)
    }
}

/// Empties the graphics device's pools, answering with the bytes it still
/// holds reserved.
///
/// Read back rather than trusted: burn drops what the cleanup answers, so
/// one refused looks exactly like one that freed nothing.
fn emptied_device() -> u64 {
    let Ok((device, _)) = crate::client::device::graphics() else {
        return 0;
    };
    device.memory_cleanup();
    device
        .memory_pool_usage()
        .map_or(0, |usage| usage.bytes_reserved)
}

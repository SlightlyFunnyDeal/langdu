//! What stands for the synthesis thread in a page of a browser: the page's
//! worker, which holds the voice and says one sentence at a time.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

use rust_i18n::t;
use wasm_bindgen::prelude::wasm_bindgen;

use self::turns::Turns;
use crate::client::voice::{Checkpoints, Reply, Request, Signals};
use crate::client::wake::Waking;
use crate::common::clip::Spoken;
use crate::reader::Reader;

#[path = "turns.rs"]
mod turns;

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Has the worker read the voice the browser keeps, which is answered
    /// with [`opened`].
    #[wasm_bindgen(js_name = openVoice)]
    fn open_voice();
    /// Has it say `sentence` as `speaker`, which is answered with [`spoke`]
    /// under the same `number`.
    fn speak(number: u32, speaker: &str, sentence: &str);
}

thread_local! {
    /// Every thread there would be: one, but for the moment another takes
    /// its place.
    static THREADS: RefCell<Vec<Turns>> = const { RefCell::new(Vec::new()) };
    /// The number the last sentence was asked for under.
    static LAST: Cell<u32> = const { Cell::new(0) };
}

/// What it is handed: what it reads, and its ends of the channels.
pub(super) struct Taken {
    pub(super) checkpoints: Checkpoints,
    pub(super) inbox: Receiver<Request>,
    pub(super) outbox: Waking<Reply>,
    pub(super) signals: Arc<Signals>,
}

/// Has the worker read the voice, and answers for it at each [`pump`].
///
// shortcut: the worker reads through a reader of its own, over CC-CEDICT, until a page has more dictionaries.
pub(super) fn start(
    taken: Taken,
    _reader: Arc<Reader>,
    _on_cpu: bool,
    _moved_batch: usize,
) -> Option<JoinHandle<()>> {
    let Checkpoints { voice, models, .. } = taken.checkpoints;
    let mut turns = Turns::new(taken.inbox, taken.outbox, taken.signals);
    if voice.is_fetched_in(&models) {
        open_voice();
    } else {
        turns.opened(Err(t!("voice.missing").into_owned()));
    }
    THREADS.with_borrow_mut(|threads| threads.push(turns));
    None
}

/// Asks the worker for what the app has asked since the last frame.
pub(crate) fn pump() {
    THREADS.with_borrow_mut(|threads| {
        threads.retain_mut(|turns| {
            let number = LAST.get().wrapping_add(1);
            match turns.look(number) {
                Ok(Some(turn)) => {
                    LAST.set(number);
                    speak(number, &turn.speaker, &turn.sentence);
                    true
                }
                Ok(None) => true,
                Err(_) => false,
            }
        });
    });
}

/// Hears that the worker read the voice, or that it would not read.
pub(crate) fn opened(would_read: bool) {
    THREADS.with_borrow_mut(|threads| {
        for turns in threads {
            turns.opened(if would_read {
                Ok(())
            } else {
                Err(t!("voice.model-unloadable", path = "PrimeTTS").into_owned())
            });
        }
    });
}

/// Hears the sentence asked for under `number`, or why it could not be said.
pub(crate) fn spoke(number: u32, spoken: Result<Spoken, String>) {
    THREADS.with_borrow_mut(|threads| {
        if let Some(turns) = threads.iter_mut().find(|turns| turns.is_for(number)) {
            turns.spoke(spoken);
        }
    });
}

/// Hears that the worker is gone, which the app learns as it would of a
/// thread that ended.
pub(crate) fn ended() {
    THREADS.take();
}

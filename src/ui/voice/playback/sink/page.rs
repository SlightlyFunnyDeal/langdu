//! Audio out in a page of a browser: the same commands, carried out once a
//! frame through the page's own player rather than on a thread.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use wasm_bindgen::prelude::wasm_bindgen;

use super::sounding::{Ending, sounded};
use super::{Command, Shared, Silence};

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Plays `samples` in place of whatever is sounding.
    #[wasm_bindgen(js_name = playSound)]
    fn play(samples: &[f32], rate: u32);
    #[wasm_bindgen(js_name = pauseSound)]
    fn pause();
    #[wasm_bindgen(js_name = resumeSound)]
    fn resume();
    #[wasm_bindgen(js_name = seekSound)]
    fn seek(seconds: f64);
    #[wasm_bindgen(js_name = stopSound)]
    fn stop();
    /// How far into the clip it is, in seconds.
    #[wasm_bindgen(js_name = soundPosition)]
    fn position() -> f64;
    /// Whether nothing is left to sound, held or not.
    #[wasm_bindgen(js_name = isSilent)]
    fn is_silent() -> bool;
}

/// What the app asks through, and what it reads back.
struct Sink {
    inbox: Receiver<Command>,
    shared: Arc<Shared>,
    ending: Ending,
}

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

/// Does what is heard on `inbox` at each [`pump`], leaving what comes of it
/// in `shared`.
pub(super) fn start(inbox: Receiver<Command>, shared: Arc<Shared>) {
    let ending = Ending::default();
    SINK.set(Some(Sink {
        inbox,
        shared,
        ending,
    }));
}

/// Carries out what was asked since the last frame, and says how far the clip
/// has got.
pub fn pump() {
    SINK.with_borrow_mut(|sink| {
        let Some(sink) = sink else {
            return;
        };
        while let Ok(command) = sink.inbox.try_recv() {
            sink.ending.heard(&command);
            sink.ending.is_sounding = apply(command, sink.ending.is_sounding);
        }
        let reached = Duration::from_secs_f64(position().max(0.0));
        (sink.shared.position).store(reached.as_millis() as u64, Ordering::Relaxed);
        if is_silent() && sink.ending.emptied() {
            sink.shared.completed.fetch_add(1, Ordering::Relaxed);
        }
    });
}

/// Carries out one command, answering whether a clip is sounding after it.
fn apply(command: Command, is_sounding: bool) -> bool {
    match command {
        Command::Play(clip, speed, silence) => {
            let rate = clip.sample_rate;
            play(&sounded(clip, speed, silence), rate);
            return true;
        }
        Command::Preview(clip, speed) => {
            let rate = clip.sample_rate;
            play(&sounded(clip, speed, Silence::default()), rate);
            return true;
        }
        Command::Pause => pause(),
        Command::Resume => resume(),
        Command::Seek(position) => seek(position.as_secs_f64()),
        Command::Stop => {
            stop();
            return false;
        }
    }
    is_sounding
}

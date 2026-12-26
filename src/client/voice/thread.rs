//! The synthesis thread itself, and the pool it computes on.

#[cfg(test)]
mod turns;

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread::{self, JoinHandle};

use crate::client::device::{outlived_here, voice_device};
use crate::client::voice::serve::{Serving, serve};
use crate::client::voice::{Checkpoints, Reply, Request, Signals};
use crate::client::wake::Waking;
use crate::reader::Reader;

/// What the thread takes with it: what it reads, and its ends of the channels.
pub(super) struct Taken {
    pub(super) checkpoints: Checkpoints,
    pub(super) inbox: Receiver<Request>,
    pub(super) outbox: Waking<Reply>,
    pub(super) signals: Arc<Signals>,
}

/// Starts the thread, reading through `reader`: on the CPU with `on_cpu`, or
/// where the graphics device is one the models are kept off, which it then
/// says, with `moved_batch` for how much a request may carry there.
///
/// # Panics
///
/// The operating system refuses a thread.
pub(super) fn start(
    taken: Taken,
    reader: Arc<Reader>,
    on_cpu: bool,
    moved_batch: usize,
) -> JoinHandle<()> {
    let pool = computing_pool();
    thread::Builder::new()
        .name("synthesis".into())
        .spawn(move || {
            pool.install(move || {
                let outbox = &taken.outbox;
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
                let serving =
                    Serving::new(&taken.checkpoints, &taken.inbox, outbox, &taken.signals);
                serve(device, reader, &serving);
            });
        })
        .expect("spawning the synthesis thread")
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

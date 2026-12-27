//! Work done off the frame, which says what it came to when it is done:
//! a fetch, an import, an export, a chapter's pictures. The voice and the
//! player keep threads of their own for as long as a session lasts.

use std::io;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::thread;

use crate::client::device::outlived_here;

#[cfg(test)]
#[path = "background/underway.rs"]
mod underway;

/// Starts `work` on a thread called `name`, whose panic the reader reads
/// through. What it comes to is its own to send.
///
/// # Errors
///
/// No thread could be started, and `work` is dropped undone.
pub fn start(name: &str, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            outlived_here();
            work();
        })
        .map(drop)
}

/// Starts `work` as [`start`] does, on a thread that waits where it waits.
///
/// # Errors
///
/// No thread could be started, and `work` is dropped undone.
pub fn start_async(name: &str, work: impl Future<Output = ()> + Send + 'static) -> io::Result<()> {
    start(name, move || {
        let _ = wait(work);
    })
}

/// What `work` comes to, this thread waiting for it. The network blocks the
/// thread that asks it, so there is next to nothing left to wait for here.
///
/// # Errors
///
/// None here, where a thread can wait.
pub fn wait<T>(work: impl Future<Output = T>) -> io::Result<T> {
    let mut work = pin!(work);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(done) = work.as_mut().poll(&mut context) {
            return Ok(done);
        }
        thread::yield_now();
    }
}

#[cfg(test)]
mod tests {
    use std::future::poll_fn;
    use std::sync::mpsc;
    use std::task::Poll;
    use std::thread;

    use super::{start, wait};
    use crate::client::device::is_outlived_here;

    /// The thread has the name it was given, which the log says of a panic,
    /// and the panic is one the reader reads through rather than one that
    /// puts the terminal back.
    #[test]
    fn work_runs_on_a_named_thread_the_reader_outlives() {
        let (says, heard) = mpsc::channel();

        start("langdu-work", move || {
            let name = thread::current().name().map(str::to_owned);
            says.send((name, is_outlived_here()))
                .expect("the test waits");
        })
        .expect("a thread");

        let ran = heard.recv().expect("the work ran");
        assert_eq!(ran, (Some("langdu-work".to_owned()), true));
        assert!(!is_outlived_here(), "the caller's thread is not the work's");
    }

    /// Work that is not ready when it is first asked after is waited for.
    #[test]
    fn what_is_not_ready_is_waited_for() {
        let mut asked = 0;
        let work = poll_fn(|_| {
            asked += 1;
            if asked == 3 {
                Poll::Ready(asked)
            } else {
                Poll::Pending
            }
        });

        assert_eq!(wait(work).expect("it waits"), 3);
    }
}

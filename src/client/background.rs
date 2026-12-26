//! Work done off the frame, which says what it came to when it is done:
//! a fetch, an import, an export, a chapter's pictures. The voice and the
//! player keep threads of their own for as long as a session lasts.

use std::io;
use std::thread;

use crate::client::device::outlived_here;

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

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use super::start;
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
}

//! Work that answers later, in a page of a browser, which has one thread to do
//! it on: what can be done at once is, and what waits on the browser is asked
//! after at each frame.

use std::cell::RefCell;
use std::io;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use self::underway::Underway;

#[path = "underway.rs"]
mod underway;

thread_local! {
    static UNDERWAY: RefCell<Underway> = const { RefCell::new(Underway::new()) };
}

/// Does `work`, whose thread would have been called `name`.
///
/// # Errors
///
/// None here, where no thread is asked for.
// shortcut: a chapter's pictures are all decoded before it is drawn; one a frame, once an illustrated book is seen to open slowly.
pub fn start(name: &str, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let _ = name;
    work();
    Ok(())
}

/// Does `work` as the browser answers what it waits for, from the next frame.
///
/// # Errors
///
/// None here.
pub fn start_async(name: &str, work: impl Future<Output = ()> + Send + 'static) -> io::Result<()> {
    let _ = name;
    UNDERWAY.with_borrow_mut(|underway| underway.add(work));
    Ok(())
}

/// What `work` comes to, where it is ready at once.
///
/// # Errors
///
/// It is not, and nothing may wait here: [`io::ErrorKind::WouldBlock`].
pub fn wait<T>(work: impl Future<Output = T>) -> io::Result<T> {
    let mut context = Context::from_waker(Waker::noop());
    match pin!(work).poll(&mut context) {
        Poll::Ready(done) => Ok(done),
        Poll::Pending => Err(io::ErrorKind::WouldBlock.into()),
    }
}

/// Asks after the work under way, once a frame.
pub fn pump() {
    // Out of its place meanwhile, for the work to start more in.
    let mut underway = UNDERWAY.take();
    underway.ask();
    UNDERWAY.with_borrow_mut(|started| {
        underway.follow(started);
        *started = underway;
    });
}

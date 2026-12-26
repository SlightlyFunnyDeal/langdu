//! Work that answers later, in a page of a browser, which has one thread to do
//! it on: what can be done at once is, and what waits on the browser is asked
//! after at each frame.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::poll_fn;
use std::io;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::thread::LocalKey;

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

/// What the page's script has answered, by the number it was asked under.
pub struct Answers<T> {
    asked: Cell<u32>,
    come: RefCell<HashMap<u32, T>>,
}

impl<T> Default for Answers<T> {
    fn default() -> Self {
        Self {
            asked: Cell::default(),
            come: RefCell::default(),
        }
    }
}

impl<T> Answers<T> {
    /// Takes the answer to what was asked under `number`.
    pub fn answer(&self, number: u32, answer: T) {
        self.come.borrow_mut().insert(number, answer);
    }
}

/// Asks the script with `ask`, handed the number to answer under in
/// `answers`, and what it answers once it has.
pub async fn answered<T>(answers: &'static LocalKey<Answers<T>>, ask: impl FnOnce(u32)) -> T {
    let number = answers.with(|answers| answers.asked.replace(answers.asked.get().wrapping_add(1)));
    ask(number);
    poll_fn(|_| {
        let answer = answers.with(|answers| answers.come.borrow_mut().remove(&number));
        answer.map_or(Poll::Pending, Poll::Ready)
    })
    .await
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

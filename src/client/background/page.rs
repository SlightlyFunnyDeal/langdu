//! Work that answers later, in a page of a browser, which has one thread to do
//! it on: it is done at once, and heard of on the next frame.

use std::io;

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

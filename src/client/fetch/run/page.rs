//! The voice fetched in a page of a browser: its script downloads a file at a
//! time, which the browser then keeps under the address it is published at.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rust_i18n::t;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::client::fetch::manifest::File;
use crate::client::fetch::{Fetchable, Said, convert, percent, unfetchable};
use crate::client::files;
use crate::client::paths::data_dir;
use crate::client::wake::Waking;

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Downloads what is at `url`, saying how much has come with [`arrived`],
    /// and has the browser keep it where [`is_as_pinned`] says to, which is
    /// answered with [`kept`], or anything else with [`failed`].
    #[wasm_bindgen(js_name = fetchFile)]
    fn fetch_file(url: &str);
    /// Gives up on the download, which is answered with [`failed`].
    #[wasm_bindgen(js_name = stopFetching)]
    fn stop_fetching();
}

/// A fetch under way.
struct Fetching {
    stop: Arc<AtomicBool>,
    says: Waking<Said>,
    /// What is still to be downloaded, the file being so first.
    left: VecDeque<&'static File>,
    /// How much is here, and how much all of it is.
    here: u64,
    whole: u64,
    said: u8,
}

thread_local! {
    static FETCHING: RefCell<Option<Fetching>> = const { RefCell::new(None) };
}

/// The one piece a page fetches.
const VOICE: Fetchable = Fetchable::PrimeTts;

/// The voice's file published at `url`, and where the voice looks for it.
fn published_at(url: &str) -> Option<(&'static File, PathBuf)> {
    (VOICE.contents().published(&data_dir())).find(|(file, _)| file.url == url)
}

/// Notes that the browser keeps the file published at `url`, answering
/// whether it is one of the voice's.
pub fn found(url: &str) -> bool {
    let published = published_at(url);
    if let Some((_, at)) = &published {
        files::note(at);
    }
    published.is_some()
}

/// The file published at `url` as the voice reads it, `bytes` being what is
/// there, and what the voice calls it; nothing for a file not of the voice.
///
/// # Errors
///
/// It is the model, and does not read as one.
pub fn unpacked(url: &str, bytes: Vec<u8>) -> Result<Option<(&'static str, Vec<u8>)>, String> {
    let contents = VOICE.contents();
    if let Some(weights) = contents.weights.filter(|weights| weights.file.url == url) {
        return Ok(Some((weights.kept_as, convert::onnx_weights(&bytes)?)));
    }
    Ok(published_at(url).map(|(file, _)| (file.name, bytes)))
}

/// Fetches what is missing of the voice, the only thing a page fetches, until
/// `stop` is set, and tells `says` how far it has got and how it ended.
///
/// # Errors
///
/// None here, where no thread is asked for.
pub fn begin(
    _: Fetchable,
    root: PathBuf,
    _: PathBuf,
    stop: Arc<AtomicBool>,
    says: Waking<Said>,
) -> io::Result<()> {
    let contents = VOICE.contents();
    let left: VecDeque<_> = (contents.published(&root))
        .filter(|(_, at)| !files::exists(at))
        .map(|(file, _)| file)
        .collect();
    let whole = contents.bytes();
    let missing: u64 = left.iter().map(|file| file.bytes).sum();
    FETCHING.set(Some(Fetching {
        stop,
        says,
        left,
        here: whole.saturating_sub(missing),
        whole,
        said: 0,
    }));
    go_on();
    Ok(())
}

/// Has the next file fetched, or says that every one is here.
fn go_on() {
    let next = FETCHING.with_borrow(|fetching| {
        fetching
            .as_ref()
            .and_then(|fetching| fetching.left.front().map(|file| file.url))
    });
    match next {
        Some(url) => fetch_file(url),
        None => end(Ok(())),
    }
}

fn end(how: Result<(), String>) {
    if let Some(fetching) = FETCHING.take() {
        let _ = fetching.says.send(Said::Ended(how.map(|()| None)));
    }
}

/// Stops the download where the reader has given up on it, which is looked
/// for once a frame.
pub fn pump() {
    let is_over = FETCHING.with_borrow(|fetching| {
        fetching
            .as_ref()
            .is_some_and(|fetching| fetching.stop.load(Ordering::Relaxed))
    });
    if is_over {
        stop_fetching();
    }
}

/// Hears that `bytes` more have come.
pub fn arrived(bytes: u32) {
    FETCHING.with_borrow_mut(|fetching| {
        let Some(fetching) = fetching else {
            return;
        };
        fetching.here += u64::from(bytes);
        let percent = percent(fetching.here, fetching.whole);
        if percent != fetching.said {
            fetching.said = percent;
            let _ = fetching.says.send(Said::Arriving(percent));
        }
    });
}

/// Whether what came from `url`, whose SHA-256 is `held`, is what the voice
/// pins; the fetch is over where it is not.
pub fn is_as_pinned(url: &str, held: &str) -> bool {
    let pinned = published_at(url)
        .and_then(|(file, _)| file.sha256)
        .unwrap_or_default();
    if held != pinned {
        let why = t!("download.mismatch", url = url, pinned = pinned, held = held);
        end(Err(why.into_owned()));
    }
    held == pinned
}

/// Hears that the browser keeps what came from `url`.
pub fn kept(url: &str) {
    found(url);
    FETCHING.with_borrow_mut(|fetching| {
        if let Some(fetching) = fetching {
            fetching.left.pop_front();
        }
    });
    go_on();
}

/// Hears that what is at `url` could not be downloaded or kept, and why.
pub fn failed(url: &str, why: &str) {
    end(Err(unfetchable(url, &why)));
}

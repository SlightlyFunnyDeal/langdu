//! The voice fetched in a page of a browser: its script downloads a file at a
//! time, which the browser then keeps under the address it is published at.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rust_i18n::t;
use wasm_bindgen::prelude::wasm_bindgen;

use super::contents::Contents;
use super::manifest::File;
use super::{Fetchable, NEARLY, convert, unfetchable};
use crate::client::files;
use crate::client::paths::data_dir;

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

/// What is heard of a fetch.
#[derive(Debug)]
pub enum Heard {
    /// This much of it is there, as a whole percent.
    Arriving(u8),
    /// It is over, and why, where it failed.
    Ended(Result<(), String>),
}

/// A fetch under way.
struct Fetching {
    stop: Arc<AtomicBool>,
    tell: Box<dyn Fn(Heard)>,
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

/// Every file of the voice, its model among them.
fn published(contents: &Contents) -> impl Iterator<Item = &'static File> {
    let model = contents.weights.as_ref().map(|weights| weights.file);
    contents.files.into_iter().flatten().chain(model)
}

fn published_at(url: &str) -> Option<&'static File> {
    published(&VOICE.contents()).find(|file| file.url == url)
}

/// Notes that the browser keeps the file published at `url`, answering
/// whether it is one of the voice's.
pub fn found(url: &str) -> bool {
    let contents = VOICE.contents();
    let Some(file) = published(&contents).find(|file| file.url == url) else {
        return false;
    };
    let root = data_dir();
    let at = contents
        .weights
        .filter(|weights| weights.file.url == url)
        .map_or_else(|| file.under(&root), |weights| weights.kept_under(&root));
    files::note(&at);
    true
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
    Ok(published_at(url).map(|file| (file.name, bytes)))
}

/// Fetches what is missing of the voice until `stop` is set, telling `tell`
/// how far it has got and how it ended.
pub fn begin(stop: Arc<AtomicBool>, tell: impl Fn(Heard) + 'static) {
    let contents = VOICE.contents();
    let root = data_dir();
    let model = contents.weights.as_ref();
    let is_missing = |file: &&File| {
        let at = model
            .filter(|weights| weights.file.url == file.url)
            .map_or_else(|| file.under(&root), |weights| weights.kept_under(&root));
        !files::exists(&at)
    };
    let left: VecDeque<_> = published(&contents).filter(is_missing).collect();
    let whole = contents.bytes();
    let missing: u64 = left.iter().map(|file| file.bytes).sum();
    FETCHING.set(Some(Fetching {
        stop,
        tell: Box::new(tell),
        left,
        here: whole.saturating_sub(missing),
        whole,
        said: 0,
    }));
    go_on();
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
        (fetching.tell)(Heard::Ended(how));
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
        let percent = (fetching.here * 100 / fetching.whole.max(1)).min(NEARLY) as u8;
        if percent != fetching.said {
            fetching.said = percent;
            (fetching.tell)(Heard::Arriving(percent));
        }
    });
}

/// Whether what came from `url`, whose SHA-256 is `held`, is what the voice
/// pins; the fetch is over where it is not.
pub fn is_as_pinned(url: &str, held: &str) -> bool {
    let pinned = published_at(url)
        .and_then(|file| file.sha256)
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

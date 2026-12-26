//! A piece fetched in a page of a browser: its script downloads a file at a
//! time. The browser keeps the voice's under the address each is published at,
//! and a dictionary is compiled from what came, which is not kept.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rust_i18n::t;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::client::background;
use crate::client::fetch::manifest::File;
use crate::client::fetch::{Fetchable, Said, convert, percent, unfetchable};
use crate::client::files;
use crate::client::paths::data_dir;
use crate::client::shelf::Staged;
use crate::client::shelf::apart::stage_fetched;
use crate::client::wake::Waking;

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Downloads what is at `url`, saying how much has come with [`arrived`],
    /// and answers with [`kept`] where it [`is_as_pinned`], or anything else
    /// with [`failed`]. It is kept for the voice's worker where it
    /// `is_the_voices`, or else for the next dictionary to be compiled from.
    #[wasm_bindgen(js_name = fetchFile)]
    fn fetch_file(url: &str, is_the_voices: bool);
    /// Gives up on the download, which is answered with [`failed`].
    #[wasm_bindgen(js_name = stopFetching)]
    fn stop_fetching();
}

/// A fetch under way.
struct Fetching {
    what: Fetchable,
    /// Where a dictionary is kept once it is compiled.
    dir: PathBuf,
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

/// The one voice a page has.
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

/// Fetches what is missing of `what` until `stop` is set, a dictionary then
/// compiled to be kept in `dir`, and tells `says` how far it has got and how it
/// ended.
///
/// # Errors
///
/// None here, where no thread is asked for.
pub fn begin(
    what: Fetchable,
    root: PathBuf,
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    says: Waking<Said>,
) -> io::Result<()> {
    let contents = what.contents();
    let left: VecDeque<_> = (contents.published(&root))
        .filter(|(_, at)| !files::exists(at))
        .map(|(file, _)| file)
        .collect();
    let whole = contents.bytes();
    let missing: u64 = left.iter().map(|file| file.bytes).sum();
    FETCHING.set(Some(Fetching {
        what,
        dir,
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

/// Has the next file fetched, or, every one being here, a dictionary compiled
/// or the voice said to have come.
fn go_on() {
    let next = FETCHING.with_borrow(|fetching| {
        let fetching = fetching.as_ref()?;
        let url = fetching.left.front().map(|file| file.url);
        Some((fetching.what, url, fetching.dir.clone()))
    });
    match next {
        Some((what, Some(url), _)) => fetch_file(url, what == VOICE),
        Some((VOICE, None, _)) => end(Ok(None)),
        Some((what, None, dir)) => {
            let compiling = async move {
                end(stage_fetched(what.name(), &dir).await.map(Some));
            };
            let _ = background::start_async("langdu-dictionary", compiling);
        }
        None => {}
    }
}

fn end(how: Result<Option<Staged>, String>) {
    if let Some(fetching) = FETCHING.take() {
        let _ = fetching.says.send(Said::Ended(how));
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

/// Whether what came from `url`, whose SHA-256 is `held`, is what the piece
/// being fetched pins; the fetch is over where it is not.
pub fn is_as_pinned(url: &str, held: &str) -> bool {
    let pinned = FETCHING
        .with_borrow(|fetching| {
            let mut left = fetching.iter().flat_map(|fetching| &fetching.left);
            left.find(|file| file.url == url)?.sha256
        })
        .unwrap_or_default();
    if held != pinned {
        let why = t!("download.mismatch", url = url, pinned = pinned, held = held);
        end(Err(why.into_owned()));
    }
    held == pinned
}

/// Hears that what came from `url` is to be read.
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

//! The network as a page of a browser has it: its script asks, and only what
//! a site lets any other read is answered.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::poll_fn;
use std::task::Poll;

use rust_i18n::t;
use wasm_bindgen::prelude::wasm_bindgen;

use super::Typed;

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Asks for what is at `url`, held to the limits the installed reader
    /// keeps, which is answered under `number` with [`came`] or [`refused`].
    #[wasm_bindgen(js_name = fetchPage)]
    fn fetch_page(number: u32, url: &str);
}

thread_local! {
    static ASKED: Cell<u32> = const { Cell::new(0) };
    static ANSWERS: RefCell<HashMap<u32, Result<Typed, String>>> = RefCell::default();
}

/// The bytes the network has at `url`, with the type its answer says they
/// are, once the browser has them.
pub(super) async fn get_typed(url: &str) -> Result<Typed, String> {
    let number = ASKED.get();
    ASKED.set(number.wrapping_add(1));
    fetch_page(number, url);
    poll_fn(|_| {
        let answer = ANSWERS.with_borrow_mut(|answers| answers.remove(&number));
        answer.map_or(Poll::Pending, Poll::Ready)
    })
    .await
}

/// Hears what is at the address asked for under `number`.
pub fn came(number: u32, bytes: Vec<u8>, content_type: Option<String>) {
    answer(number, Ok((bytes, content_type)));
}

/// Hears that the address asked for under `number` was not read, and why. A
/// browser gives no reason where the site is not a page's to read, nor where
/// it `is_offline`.
pub fn refused(number: u32, why: Option<String>, is_offline: bool) {
    let why = why.unwrap_or_else(|| {
        if is_offline {
            t!("article.offline").into_owned()
        } else {
            t!("article.closed").into_owned()
        }
    });
    answer(number, Err(why));
}

fn answer(number: u32, answer: Result<Typed, String>) {
    ANSWERS.with_borrow_mut(|answers| answers.insert(number, answer));
}

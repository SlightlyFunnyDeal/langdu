//! The network as a page of a browser has it: its script asks, and only what
//! a site lets any other read is answered.

use rust_i18n::t;
use wasm_bindgen::prelude::wasm_bindgen;

use super::{MOST, TIMEOUT, Typed};
use crate::client::background::{Answers, answered};

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Asks for what is at `url`, for `patience` milliseconds and `most` bytes
    /// at most, which is answered under `number` with [`came`] or [`refused`].
    #[wasm_bindgen(js_name = fetchPage)]
    fn fetch_page(number: u32, url: &str, patience: u32, most: u32);
}

thread_local! {
    static ANSWERS: Answers<Result<Typed, String>> = Answers::default();
}

/// The bytes the network has at `url`, with the type its answer says they
/// are, once the browser has them.
pub(super) async fn get_typed(url: &str) -> Result<Typed, String> {
    let patience = TIMEOUT.as_millis() as u32;
    answered(&ANSWERS, |number| fetch_page(number, url, patience, MOST)).await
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
    ANSWERS.with(|answers| answers.answer(number, answer));
}

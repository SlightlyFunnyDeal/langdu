//! A dictionary compiled in a page of a browser: by a worker of its own, which
//! its script starts and lets go of, so that the page goes on being drawn and
//! what compiling takes of memory is given back.

use std::path::{Path, PathBuf};

use wasm_bindgen::prelude::wasm_bindgen;

use super::{Compiled, Staged};
use crate::client::background::{Answers, answered};

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Has a worker compile the file downloaded last, as the fetch called
    /// `what` lists it, or with no name the files the reader chose last, which
    /// is answered under `number` with [`compiled`].
    #[wasm_bindgen(js_name = compileDictionary)]
    fn compile(number: u32, what: &str);
}

thread_local! {
    static COMPILING: Answers<Result<Compiled, String>> = Answers::default();
}

/// Stages the dictionary the files the reader chose last hold, called as they
/// call it: the script has them, and here they are only named.
pub async fn stage_picked(_: &[PathBuf], _: Option<&str>, dir: &Path) -> Result<Staged, String> {
    stage_apart("", dir).await
}

/// Stages the dictionary the fetch called `what` has just downloaded.
///
/// # Errors
///
/// It does not compile.
pub async fn stage_fetched(what: &str, dir: &Path) -> Result<Staged, String> {
    stage_apart(what, dir).await
}

async fn stage_apart(what: &str, dir: &Path) -> Result<Staged, String> {
    let compiled = answered(&COMPILING, |number| compile(number, what)).await;
    Staged::of(compiled?, dir)
}

/// Hears what the worker asked under `number` made, or why it made nothing.
pub fn compiled(number: u32, made: Result<Compiled, String>) {
    COMPILING.with(|compiling| compiling.answer(number, made));
}

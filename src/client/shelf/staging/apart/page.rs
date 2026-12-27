//! A dictionary compiled in a page of a browser: by a worker of its own, which
//! its script starts and lets go of, so that the page goes on being drawn and
//! what compiling takes of memory is given back.

use std::path::{Path, PathBuf};

use wasm_bindgen::prelude::wasm_bindgen;

use super::{Compiled, Staged};
use crate::client::background::{Answers, answered};

#[wasm_bindgen(raw_module = "../page.js")]
extern "C" {
    /// Has a worker compile the files the reader chose last where it
    /// `is_picked`, or else the one downloaded last, which is answered under
    /// `number` with [`compiled`].
    #[wasm_bindgen(js_name = compileDictionary)]
    fn compile(number: u32, is_picked: bool);
}

thread_local! {
    static COMPILING: Answers<Result<Compiled, String>> = Answers::default();
}

/// Stages the dictionary the files the reader chose last hold, called as they
/// call it: the script has them, and here they are only named.
///
/// # Errors
///
/// They do not compile.
pub async fn stage_picked(_: &[PathBuf], _: Option<&str>, dir: &Path) -> Result<Staged, String> {
    stage(true, dir).await
}

/// Stages the dictionary a fetch has just downloaded.
///
/// # Errors
///
/// It does not compile.
pub async fn stage_fetched(dir: &Path) -> Result<Staged, String> {
    stage(false, dir).await
}

async fn stage(is_picked: bool, dir: &Path) -> Result<Staged, String> {
    let compiled = answered(&COMPILING, |number| compile(number, is_picked)).await;
    Staged::of(compiled?, dir)
}

/// Hears what the worker asked under `number` made, or why it made nothing.
pub fn compiled(number: u32, made: Result<Compiled, String>) {
    COMPILING.with(|compiling| compiling.answer(number, made));
}

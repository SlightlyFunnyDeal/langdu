//! langdu (朗讀): a Chinese reader with dictionary popups and per-sentence
//! text-to-speech, in a terminal, a window or a page of a browser.

// A page has one voice and part of the commands, over the code of them all.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

rust_i18n::i18n!("assets/locales", fallback = "en");

#[cfg(not(target_arch = "wasm32"))]
mod cli;
mod client;
mod common;
mod dictionary;
mod epub;
mod reader;
#[cfg(test)]
mod test_process;
mod tts;
mod ui;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
pub use cli::run;

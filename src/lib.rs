//! langdu (朗讀): a Chinese reader with dictionary popups and per-sentence
//! text-to-speech, in a terminal or a window.

rust_i18n::i18n!("assets/locales", fallback = "en");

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

pub use cli::run;

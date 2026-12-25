//! What the window needs before it can open: its fonts, for a build with none
//! in it.

use std::io::{self, IsTerminal, Write};
use std::sync::atomic::AtomicBool;

use rust_i18n::t;

use crate::client::fetch::{Fetchable, Fetched, fetch};
use crate::client::paths::data_dir;
use crate::ui::byte_size;

/// Downloads the window's fonts where none are built in and they are not there
/// yet, saying so on stderr.
///
/// # Errors
///
/// The download failed, said with why; what arrived is kept, and the next one
/// goes on from it.
pub fn fetch_fonts() -> Result<(), String> {
    let root = data_dir();
    let missing = Fetchable::Fonts.bytes_missing(&root);
    let mut told = io::stderr();
    let is_terminal = told.is_terminal();
    fetch_missing(missing, &mut told, is_terminal, |say| {
        fetch(Fetchable::Fonts, &root, &AtomicBool::default(), say)
    })
}

/// Runs `fetch` for the `missing` bytes of the fonts, if any are, saying so in
/// one line of `out`, its percent rewritten in place where `out` is a terminal.
fn fetch_missing(
    missing: u64,
    out: &mut impl Write,
    is_terminal: bool,
    fetch: impl FnOnce(&mut dyn FnMut(Fetched)) -> Result<(), String>,
) -> Result<(), String> {
    if missing == 0 {
        return Ok(());
    }
    tracing::info!("downloading the window's fonts: {missing} bytes");
    let line = t!("cli.fonts.arriving", size = byte_size(missing));
    // Nowhere to say it is no reason not to open the window.
    let _ = write!(out, "{line}");
    let _ = out.flush();
    let fetched = fetch(&mut |step| {
        if let (Fetched::Arriving(percent), true) = (step, is_terminal) {
            let _ = write!(out, "\r{line} {percent}%");
            let _ = out.flush();
        }
    });
    let _ = writeln!(out);
    fetched.map_err(|why| t!("cli.fonts.failed", error = why).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is said of a fetch that gets half way and then ends as `ended`,
    /// and what comes of it.
    fn said(is_terminal: bool, ended: Result<(), String>) -> (String, Result<(), String>) {
        let mut out = Vec::new();
        let came = fetch_missing(34_000_000, &mut out, is_terminal, |say| {
            say(Fetched::Arriving(1));
            say(Fetched::Arriving(50));
            ended
        });
        (String::from_utf8(out).expect("text"), came)
    }

    /// A terminal has the percent moving on one line; a file or a pipe has the
    /// line alone.
    #[test]
    fn the_percent_moves_only_on_a_terminal() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let line = t!("cli.fonts.arriving", size = "34 MB");

        let (on_terminal, came) = said(true, Ok(()));
        assert_eq!(on_terminal, format!("{line}\r{line} 1%\r{line} 50%\n"));
        assert_eq!(came, Ok(()));

        let (off_terminal, _) = said(false, Ok(()));
        assert_eq!(off_terminal, format!("{line}\n"));
    }

    /// A download that fails ends its line, and is why the window does not
    /// open.
    #[test]
    fn a_failed_download_says_why() {
        let (out, came) = said(true, Err("no network".to_owned()));

        assert!(out.ends_with("50%\n"), "{out:?}");
        let why = came.expect_err("it failed");
        assert!(why.contains("no network"), "{why}");
    }

    /// Fonts that are there, or built in as a clone's are, are neither
    /// downloaded nor spoken of.
    #[test]
    fn fonts_not_missing_are_not_downloaded() {
        assert_eq!(Fetchable::Fonts.bytes_missing(&data_dir()), 0);

        let mut out = Vec::new();
        let came = fetch_missing(0, &mut out, true, |_| panic!("it fetched"));

        assert_eq!((came, out), (Ok(()), Vec::new()));
    }
}

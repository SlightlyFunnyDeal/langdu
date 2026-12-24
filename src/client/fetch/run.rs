//! One fetch from its first file to its last, told of as it goes.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::contents::Published;
use super::download::{Watch, agent, download};
use super::manifest::File;
use super::{Fetched, PART, unpackable, unwritable};

/// The most said of a fetch still going: the last of it is checked, and may
/// be rewritten, once all of it has arrived.
const NEARLY: u64 = 99;

/// A fetch under way: where it writes, whether it is to stop, and how far it
/// has got.
pub(super) struct Run<'a> {
    agent: ureq::Agent,
    root: &'a Path,
    stop: &'a AtomicBool,
    say: &'a mut dyn FnMut(Fetched),
    /// How long the files it is through are, and all of them.
    through: u64,
    whole: u64,
    /// The percent last said.
    said: Option<u8>,
}

impl<'a> Run<'a> {
    /// A fetch of `whole` bytes into `root`.
    pub(super) fn new(
        root: &'a Path,
        whole: u64,
        stop: &'a AtomicBool,
        say: &'a mut dyn FnMut(Fetched),
    ) -> Self {
        Self {
            agent: agent(),
            root,
            stop,
            say,
            through: 0,
            whole,
            said: None,
        }
    }

    /// Fetches `files`, each kept as it is published.
    pub(super) fn fetch_all<'f>(
        &mut self,
        files: impl IntoIterator<Item = &'f File>,
    ) -> Result<(), String> {
        for file in files {
            let to = file.under(self.root);
            let did = if self.download(file, &to)? {
                Fetched::Downloaded(to)
            } else {
                Fetched::Present(to)
            };
            (self.say)(did);
        }
        Ok(())
    }

    /// Fetches files their publisher writes again in place under one address,
    /// unpinned: a part left by a download cut short may be of the file as it
    /// was, and the rest of today's would not fit it, so each starts over.
    pub(super) fn fetch_rewritten<'f>(
        &mut self,
        files: impl IntoIterator<Item = &'f File>,
    ) -> Result<(), String> {
        for file in files {
            let _ = fs::remove_file(file.under(self.root).with_added_extension(PART));
            self.fetch_all([file])?;
        }
        Ok(())
    }

    /// Fetches weights published in another format, kept as safetensors: the
    /// published file is fetched, rewritten and let go of.
    pub(super) fn fetch_converted(&mut self, weights: &Published<'_>) -> Result<(), String> {
        let to = weights.kept_under(self.root);
        if to.is_file() {
            (self.say)(Fetched::Present(to));
            return Ok(());
        }
        let published = weights.file.under(self.root);
        self.download(weights.file, &published)?;
        let part = to.with_added_extension(PART);
        (weights.rewrite)(&published, &part).map_err(|error| unpackable(&published, &error))?;
        fs::rename(&part, &to).map_err(|error| unwritable(&to, &error))?;
        let _ = fs::remove_file(&published);
        (self.say)(Fetched::Downloaded(to));
        Ok(())
    }

    /// Downloads `file` to `to`, saying how far the whole fetch has got each
    /// time that comes to another percent.
    fn download(&mut self, file: &File, to: &Path) -> Result<bool, String> {
        let (through, whole) = (self.through, self.whole.max(1));
        let (say, said) = (&mut self.say, &mut self.said);
        let mut told = |held: u64| {
            let percent = ((through + held) * 100 / whole).min(NEARLY) as u8;
            if said.replace(percent) != Some(percent) {
                say(Fetched::Arriving(percent));
            }
        };
        let watch = Watch {
            stop: self.stop,
            told: &mut told,
        };
        let is_new = download(&self.agent, file.url, to, file.sha256, watch)?;
        self.through += file.bytes;
        Ok(is_new)
    }
}

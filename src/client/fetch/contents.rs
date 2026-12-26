//! What each fetch downloads: the files kept as they are published, and the
//! weights rewritten as they arrive.

use std::path::{Path, PathBuf};

use super::manifest::{
    FONTS, File, KOKORO_CHECKPOINT, KOKORO_FILES, PRIMETTS_FILES, PRIMETTS_MODEL, RECORDINGS,
    TRANSLATOR, TRANSLATOR_1_7B, VOICE,
};
use super::{Fetchable, PART, convert};
use crate::client::files;
use crate::client::voice::{KOKORO_WEIGHTS, PRIMETTS_WEIGHTS};

/// Everything one fetch downloads.
pub(super) struct Contents {
    /// What is kept as it is published, in the order it is fetched.
    pub(super) files: [&'static [File]; 2],
    /// What is rewritten, fetched after the rest.
    pub(super) weights: Option<Published<'static>>,
}

/// Weights as their authors publish them, and how they are rewritten as
/// safetensors.
pub(super) struct Published<'a> {
    pub(super) file: &'a File,
    /// What the safetensors are called, beside where the file was fetched to.
    pub(super) kept_as: &'a str,
    pub(super) rewrite: fn(&Path, &Path) -> Result<(), String>,
}

impl Published<'_> {
    /// Where the safetensors are kept under `root`.
    pub(super) fn kept_under(&self, root: &Path) -> PathBuf {
        root.join(self.file.dir).join(self.kept_as)
    }
}

impl Contents {
    const fn kept(files: &'static [File]) -> Self {
        Self {
            files: [files, &[]],
            weights: None,
        }
    }

    /// How long everything it downloads is.
    pub(super) fn bytes(&self) -> u64 {
        let weights = self.weights.as_ref().map(|weights| weights.file);
        let files = self.files.into_iter().flatten().chain(weights);
        files.map(|file| file.bytes).sum()
    }

    /// Each file it downloads, the weights last, with where what is read of
    /// it is kept under `root`.
    pub(super) fn published(&self, root: &Path) -> impl Iterator<Item = (&'static File, PathBuf)> {
        let files = self.files.into_iter().flatten();
        let files = files.map(|file| (file, file.under(root)));
        files.chain((self.weights.iter()).map(|weights| (weights.file, weights.kept_under(root))))
    }
}

impl Fetchable {
    /// What fetching it downloads.
    pub(super) fn contents(self) -> Contents {
        match self {
            Self::Models => Contents {
                files: [&VOICE, &TRANSLATOR],
                weights: None,
            },
            Self::Qwen3 => Contents::kept(&VOICE),
            Self::Translator => Contents::kept(&TRANSLATOR),
            Self::Translator1_7b => Contents::kept(&TRANSLATOR_1_7B),
            Self::Recordings => Contents::kept(std::slice::from_ref(&RECORDINGS)),
            Self::Fonts => Contents::kept(std::slice::from_ref(&FONTS)),
            Self::Kokoro => Contents {
                files: [&KOKORO_FILES, &[]],
                weights: Some(Published {
                    file: &KOKORO_CHECKPOINT,
                    kept_as: KOKORO_WEIGHTS,
                    rewrite: convert::write_safetensors,
                }),
            },
            Self::PrimeTts => Contents {
                files: [&PRIMETTS_FILES, &[]],
                weights: Some(Published {
                    file: &PRIMETTS_MODEL,
                    kept_as: PRIMETTS_WEIGHTS,
                    rewrite: convert::write_onnx_weights,
                }),
            },
            _ => Contents::kept(self.dictionary().map_or(&[], |listed| listed.files)),
        }
    }

    /// How much of it is still to be downloaded into `root`: none where
    /// everything is there or built in, and what a download cut short left
    /// taken off.
    #[must_use]
    pub fn bytes_missing(self, root: &Path) -> u64 {
        if self.is_built_in() {
            return 0;
        }
        (self.contents().published(root))
            .filter(|(_, at)| !files::exists(at))
            .map(|(file, _)| bytes_missing_of(file, root))
            .sum()
    }
}

fn bytes_missing_of(file: &File, root: &Path) -> u64 {
    let to = file.under(root);
    if files::exists(&to) {
        return 0;
    }
    let held = std::fs::metadata(to.with_added_extension(PART)).map_or(0, |part| part.len());
    // A part of the whole length is not the file until it is checked.
    file.bytes.saturating_sub(held).max(1)
}

//! What synthesis reports to its caller.

use std::fmt;

/// A failure loading or running the model.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The checkpoint's `config.json` could not be parsed.
    Config(serde_json::Error),
    /// The checkpoint's weights could not be read.
    Weights(String),
    /// The checkpoint's `config.json` parsed, but states dimensions that
    /// disagree with each other.
    Inconsistent(String),
    /// The text tokenizer could not be read, or could not encode a sentence.
    Tokenizer(String),
    /// The caller asked for something this checkpoint cannot give: a voice or
    /// a language it does not hold, or a sentence longer than it can address.
    Request(String),
    /// The backend could not run what it was asked to.
    Device(String),
    /// A model ended its turn without saying any of it: an utterance with
    /// no frames, or a translation with no tokens.
    Silent,
    /// The caller asked generation to stop before the batch finished.
    Cancelled,
    /// The checkpoint holds different tensors from the ones the configuration
    /// describes, in one direction or both.
    Mismatch {
        /// Model parameters the checkpoint did not supply.
        missing: Vec<String>,
        /// Checkpoint tensors the model had nowhere to put.
        unused: Vec<String>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(source) => write!(formatter, "reading config.json: {source}"),
            Self::Weights(reason) => write!(formatter, "reading the weights: {reason}"),
            Self::Inconsistent(reason) => {
                write!(formatter, "the configuration contradicts itself: {reason}")
            }
            Self::Tokenizer(reason) => write!(formatter, "tokenizing the text: {reason}"),
            Self::Request(reason) => {
                write!(formatter, "the checkpoint cannot do that: {reason}")
            }
            Self::Device(reason) => write!(formatter, "running on the device: {reason}"),
            Self::Silent => write!(formatter, "it ended its turn without saying any of it"),
            Self::Cancelled => write!(formatter, "generation was asked to stop"),
            Self::Mismatch { missing, unused } => write!(
                formatter,
                "the checkpoint does not match the configuration: \
                 {} parameters unfilled{}, {} tensors unplaced{}",
                missing.len(),
                first(missing),
                unused.len(),
                first(unused),
            ),
        }
    }
}

/// Names one example, so a mismatch of hundreds still says where to look.
fn first(paths: &[String]) -> String {
    paths
        .first()
        .map_or_else(String::new, |path| format!(" (such as {path})"))
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Config(source) => Some(source),
            Self::Weights(_)
            | Self::Inconsistent(_)
            | Self::Tokenizer(_)
            | Self::Request(_)
            | Self::Device(_)
            | Self::Silent
            | Self::Cancelled
            | Self::Mismatch { .. } => None,
        }
    }
}

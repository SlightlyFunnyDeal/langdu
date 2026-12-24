//! What a voice that knows how long it holds every symbol gives back for a
//! sentence: its samples, and where in them it left each word.

use burn::prelude::*;

/// A sentence, spoken.
#[derive(Debug, Clone)]
pub struct Said {
    /// The samples, at the voice's own rate.
    pub samples: Tensor<1>,
    /// For each word of the sentence, the sample at which the voice leaves
    /// it: a word nothing is said for is left where the one before it is.
    pub leaves: Vec<usize>,
}

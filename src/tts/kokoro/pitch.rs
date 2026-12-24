//! How the utterance is intoned: a pitch and an energy for every half
//! frame, read off the phonemes once each is as long as it lasts.

use burn::prelude::*;

use super::adain::AdaInBlock;
use crate::tts::Error;
use crate::tts::layers::{BiLstm, Conv};
use crate::tts::weights::Weights;

const PREFIX: &str = "predictor.module";

/// Styled blocks in each contour's branch.
const BLOCKS: usize = 3;

/// The pitch and the energy, off one LSTM they share.
#[derive(Debug)]
pub(super) struct Intonation {
    shared: BiLstm,
    pitch: Contour,
    energy: Contour,
}

impl Intonation {
    pub(super) fn read(weights: &mut Weights<'_>) -> Result<Self, Error> {
        Ok(Self {
            shared: BiLstm::read(weights, &format!("{PREFIX}.shared"))?,
            pitch: Contour::read(weights, "F0")?,
            energy: Contour::read(weights, "N")?,
        })
    }

    /// `[1, frames, width]`, the duration encoder's output held for each
    /// phoneme's frames, to a pitch and an energy of `[1, 2 * frames]`.
    pub(super) fn forward(&self, frames: Tensor<3>, style: &Tensor<2>) -> (Tensor<2>, Tensor<2>) {
        let shared = self.shared.forward(frames).swap_dims(1, 2);
        (
            self.pitch.forward(shared.clone(), style),
            self.energy.forward(shared, style),
        )
    }
}

/// One value per half frame: the blocks that double the frames, and the
/// projection down to the one channel.
#[derive(Debug)]
struct Contour {
    blocks: Vec<AdaInBlock>,
    projection: Conv,
}

impl Contour {
    fn read(weights: &mut Weights<'_>, name: &str) -> Result<Self, Error> {
        let blocks = (0..BLOCKS)
            .map(|at| AdaInBlock::read(weights, &format!("{PREFIX}.{name}.{at}")))
            .collect::<Result<_, Error>>()?;
        Ok(Self {
            blocks,
            projection: Conv::same(weights, &format!("{PREFIX}.{name}_proj"), 1)?,
        })
    }

    fn forward(&self, mut x: Tensor<3>, style: &Tensor<2>) -> Tensor<2> {
        for block in &self.blocks {
            x = block.forward(x, style.clone());
        }
        self.projection.forward(x).squeeze_dim(1)
    }
}

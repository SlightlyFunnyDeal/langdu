//! The decoder: the aligned text features, the pitch and the energy
//! brought together under the speaker's style, then the vocoder.

use burn::prelude::*;
use burn::tensor::ops::ConvOptions;

use super::adain::AdaInBlock;
use super::generator::Generator;
use crate::tts::Error;
use crate::tts::layers::Conv;
use crate::tts::stft::IstftConfig;
use crate::tts::weights::Weights;

const PREFIX: &str = "decoder.module";

/// The decoder, up to the spectrum the inverse transform speaks.
#[derive(Debug)]
pub(super) struct Decoder {
    /// Each contour from two values a frame to one.
    pitch: Conv,
    energy: Conv,
    encode: AdaInBlock,
    /// The text features at the width they are fed back in at.
    residual: Conv,
    decode: Vec<AdaInBlock>,
    generator: Generator,
}

impl Decoder {
    pub(super) fn read(weights: &mut Weights<'_>, config: &IstftConfig) -> Result<Self, Error> {
        let halving = || ConvOptions::new([2], [1], [1], 1);
        let mut decode = Vec::new();
        while weights.holds(&format!("{PREFIX}.decode.{}.conv1.weight_v", decode.len())) {
            let prefix = format!("{PREFIX}.decode.{}", decode.len());
            decode.push(AdaInBlock::read(weights, &prefix)?);
        }
        Ok(Self {
            pitch: Conv::read(weights, &format!("{PREFIX}.F0_conv"), halving())?,
            energy: Conv::read(weights, &format!("{PREFIX}.N_conv"), halving())?,
            encode: AdaInBlock::read(weights, &format!("{PREFIX}.encode"))?,
            residual: Conv::same(weights, &format!("{PREFIX}.asr_res.0"), 1)?,
            decode,
            generator: Generator::read(weights, config)?,
        })
    }

    /// `[1, width, frames]` of text features and `[1, 2 * frames]` each of
    /// pitch and energy, with the excitation's spectrum, to the spectrum
    /// spoken.
    pub(super) fn forward(
        &self,
        aligned: Tensor<3>,
        contours: [Tensor<2>; 2],
        style: &Tensor<2>,
        excitation: &Tensor<3>,
    ) -> Tensor<3> {
        let [pitch, energy] = contours;
        let pitch = self.pitch.forward(pitch.unsqueeze_dim(1));
        let energy = self.energy.forward(energy.unsqueeze_dim(1));
        let residual = self.residual.forward(aligned.clone());
        let mut x = self.encode.forward(
            Tensor::cat(vec![aligned, pitch.clone(), energy.clone()], 1),
            style.clone(),
        );
        // The block that doubles the frames is the last to be fed what
        // was said at the frame rate.
        let mut is_at_frame_rate = true;
        for block in &self.decode {
            if is_at_frame_rate {
                x = Tensor::cat(vec![x, residual.clone(), pitch.clone(), energy.clone()], 1);
            }
            x = block.forward(x, style.clone());
            is_at_frame_rate &= !block.is_doubling();
        }
        self.generator.forward(x, style, excitation)
    }
}

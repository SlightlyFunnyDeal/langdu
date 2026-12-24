//! The flow, run backwards: from what the encoder says of each frame to
//! what the decoder speaks from, in the speaker's voice.

use burn::prelude::*;
use burn::tensor::activation::{sigmoid, tanh};

use crate::tts::Error;
use crate::tts::layers::Conv;
use crate::tts::stft::halves;
use crate::tts::weights::Weights;

const PREFIX: &str = "flow.flows";

/// Couplings in the flow, numbered two apart: a flip of the channels sits
/// between each and the next, and holds no weights.
const COUPLINGS: usize = 4;

/// Gated convolutions in a coupling.
const GATED: usize = 4;

#[derive(Debug)]
pub(super) struct Flow {
    couplings: Vec<Coupling>,
}

impl Flow {
    pub(super) fn read(weights: &mut Weights<'_>) -> Result<Self, Error> {
        Ok(Self {
            couplings: (0..COUPLINGS)
                .map(|at| Coupling::read(weights, &format!("{PREFIX}.{}", 2 * at)))
                .collect::<Result<_, Error>>()?,
        })
    }

    /// `[1, width, frames]` back through every coupling, last first, the
    /// channels flipped before each. `speaker` is `[1, width, 1]`.
    pub(super) fn reversed(&self, mut x: Tensor<3>, speaker: &Tensor<3>) -> Tensor<3> {
        for coupling in self.couplings.iter().rev() {
            x = coupling.reversed(x.flip([1]), speaker);
        }
        x
    }
}

/// A coupling: half the channels say what the other half is moved by.
#[derive(Debug)]
struct Coupling {
    pre: Conv,
    /// The speaker, to what every gated convolution adds to its gates.
    speaker: Conv,
    /// A convolution to the gates, and one from what they let through to
    /// what is passed on and what is kept.
    gated: Vec<(Conv, Conv)>,
    post: Conv,
}

impl Coupling {
    fn read(weights: &mut Weights<'_>, prefix: &str) -> Result<Self, Error> {
        Ok(Self {
            pre: Conv::same(weights, &format!("{prefix}.pre"), 1)?,
            speaker: Conv::same(weights, &format!("{prefix}.enc.cond_layer"), 1)?,
            gated: (0..GATED)
                .map(|at| {
                    Ok((
                        Conv::same(weights, &format!("{prefix}.enc.in_layers.{at}"), 1)?,
                        Conv::same(weights, &format!("{prefix}.enc.res_skip_layers.{at}"), 1)?,
                    ))
                })
                .collect::<Result<_, Error>>()?,
            post: Conv::same(weights, &format!("{prefix}.post"), 1)?,
        })
    }

    fn reversed(&self, x: Tensor<3>, speaker: &Tensor<3>) -> Tensor<3> {
        let [kept, moved] = halves(x);
        let by = self
            .post
            .forward(self.gate(self.pre.forward(kept.clone()), speaker));
        Tensor::cat(vec![kept, moved - by], 1)
    }

    /// The sum of what each gated convolution keeps, all but the last
    /// passing the rest on to the next.
    fn gate(&self, mut x: Tensor<3>, speaker: &Tensor<3>) -> Tensor<3> {
        let [_, width, _] = x.dims();
        let steering = self.speaker.forward(speaker.clone());
        let mut kept: Option<Tensor<3>> = None;
        for (at, (gates, onward)) in self.gated.iter().enumerate() {
            let gates =
                gates.forward(x.clone()) + steering.clone().narrow(1, at * 2 * width, 2 * width);
            let through =
                tanh(gates.clone().narrow(1, 0, width)) * sigmoid(gates.narrow(1, width, width));
            let onward = onward.forward(through);
            let keeping = if at + 1 == self.gated.len() {
                onward
            } else {
                x = x + onward.clone().narrow(1, 0, width);
                onward.narrow(1, width, width)
            };
            kept = Some(match kept {
                Some(kept) => kept + keeping,
                None => keeping,
            });
        }
        kept.unwrap_or(x)
    }
}

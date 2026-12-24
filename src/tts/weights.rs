//! A CPU voice's checkpoint, read a tensor at a time under the names it was
//! published with.
//!
//! A checkpoint stores most convolutions as a weight-norm pair, a
//! direction and a length, which no layer here keeps apart: the pair is
//! folded into the kernel as it is read.

use std::collections::BTreeMap;

use burn::prelude::*;
use burn::store::burn_pack::Tensor as Stored;
use burn::tensor::{DType, TensorData};

use crate::tts::Error;
use crate::tts::load::lazy_tensors;

/// Tensors Kokoro's checkpoint holds and nothing here runs: the pooled output
/// of its phoneme BERT, which synthesis never reads.
const UNREAD: [&str; 1] = ["bert.module.pooler."];

/// What is left of a checkpoint to read, and the device it is read onto.
#[derive(Debug)]
pub(in crate::tts) struct Weights<'a> {
    stored: BTreeMap<String, Stored>,
    device: &'a Device,
}

impl<'a> Weights<'a> {
    /// Opens a `model.safetensors`.
    pub(in crate::tts) fn read(weights: Vec<u8>, device: &'a Device) -> Result<Self, Error> {
        let stored = lazy_tensors(weights)?;
        Ok(Self { stored, device })
    }

    /// The tensor called `name`, which is read once.
    pub(in crate::tts) fn take<const D: usize>(&mut self, name: &str) -> Result<Tensor<D>, Error> {
        self.optional(name)?.ok_or_else(|| Error::Mismatch {
            missing: vec![name.to_owned()],
            unused: Vec::new(),
        })
    }

    /// The tensor called `name`, if the checkpoint holds one.
    pub(in crate::tts) fn optional<const D: usize>(
        &mut self,
        name: &str,
    ) -> Result<Option<Tensor<D>>, Error> {
        let Some(stored) = self.stored.remove(name) else {
            return Ok(None);
        };
        let shape = stored.shape.clone();
        if stored.dtype != DType::F32 || shape.num_dims() != D {
            return Err(Error::Weights(format!(
                "{name} is {:?} of {shape:?}, where {D} dimensions of f32 were expected",
                stored.dtype
            )));
        }
        let bytes = stored
            .into_bytes()
            .map_err(|why| Error::Weights(format!("{name}: {why}")))?;
        let read = TensorData::from_bytes(bytes, shape, DType::F32);
        Ok(Some(Tensor::from_data(read, self.device)))
    }

    /// Whether a tensor called `name` is still to be read.
    pub(in crate::tts) fn holds(&self, name: &str) -> bool {
        self.stored.contains_key(name)
    }

    /// The kernel of the convolution under `prefix`, folded from its
    /// weight-norm pair where that is how it is stored.
    pub(in crate::tts) fn kernel(&mut self, prefix: &str) -> Result<Tensor<3>, Error> {
        if let Some(kernel) = self.optional(&format!("{prefix}.weight"))? {
            return Ok(kernel);
        }
        let direction: Tensor<3> = self.take(&format!("{prefix}.weight_v"))?;
        let length: Tensor<3> = self.take(&format!("{prefix}.weight_g"))?;
        let norm = direction.clone().square().sum_dim(2).sum_dim(1).sqrt();
        Ok(direction * (length / norm))
    }

    /// Ends the reading, failing if the checkpoint held a tensor nothing
    /// asked for: a model built from fewer tensors than were trained is not
    /// the model.
    pub(in crate::tts) fn finish(self) -> Result<(), Error> {
        let unused: Vec<String> = self
            .stored
            .into_keys()
            .filter(|name| !UNREAD.iter().any(|prefix| name.starts_with(prefix)))
            .collect();
        if unused.is_empty() {
            Ok(())
        } else {
            Err(Error::Mismatch {
                missing: Vec::new(),
                unused,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::test_checkpoint::written;
    use crate::tts::test_support::assert_close;

    fn checkpoint() -> Vec<u8> {
        written(&[
            ("conv.weight_v".to_owned(), vec![2, 3, 4]),
            ("conv.weight_g".to_owned(), vec![2, 1, 1]),
            ("conv.bias".to_owned(), vec![2]),
        ])
    }

    #[test]
    fn a_weight_norm_pair_folds_into_a_kernel_as_long_as_its_length() {
        let device = Device::flex();
        let mut weights = Weights::read(checkpoint(), &device).expect("a checkpoint");
        let length: Tensor<3> = Weights::read(checkpoint(), &device)
            .expect("a checkpoint")
            .take("conv.weight_g")
            .expect("the length");

        let kernel = weights.kernel("conv").expect("a kernel");

        assert_eq!(kernel.dims(), [2, 3, 4]);
        let norms = kernel.square().sum_dim(2).sum_dim(1).sqrt();
        assert_close(norms, length.abs(), 1e-5);
    }

    #[test]
    fn a_tensor_nothing_read_is_reported() {
        let device = Device::flex();
        let mut weights = Weights::read(checkpoint(), &device).expect("a checkpoint");
        weights.kernel("conv").expect("a kernel");

        let Err(Error::Mismatch { missing, unused }) = weights.finish() else {
            panic!("the bias went unread and unreported");
        };

        assert_eq!(missing, [] as [String; 0]);
        assert_eq!(unused, ["conv.bias"]);
    }

    #[test]
    fn a_tensor_the_checkpoint_lacks_is_reported() {
        let device = Device::flex();
        let mut weights = Weights::read(checkpoint(), &device).expect("a checkpoint");

        let Err(Error::Mismatch { missing, .. }) = weights.take::<1>("conv.scale") else {
            panic!("a tensor that is not there was read");
        };

        assert_eq!(missing, ["conv.scale"]);
    }
}

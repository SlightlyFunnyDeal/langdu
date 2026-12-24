//! A checkpoint's tensors, each read only when it is applied, from a header
//! parsed once.
//!
//! burn-store 0.22.1 does the same behind `SafetensorsStore::from_bytes`,
//! but parses the whole header again for every tensor it reads: 0.18 s of
//! Kokoro's 0.6 s load. burn-store 0.23 parses it once, as this does, and
//! this goes when burn reaches 0.23.

use std::collections::BTreeMap;
use std::sync::Arc;

use burn::store::bridge;
use burn::store::burn_pack::{Error as PackError, Tensor as PackTensor};
use burn::tensor::{BoolStore, DType, Shape, TensorData};
use safetensors::{Dtype, SafeTensors};

use crate::tts::error::Error;
use crate::tts::load::{KeepGoing, unstopped};

/// Every tensor in a safetensors file, by name. Each copies its bytes out of
/// `weights` only when drawn, so one is widened at a time.
pub(in crate::tts) fn lazy_tensors(
    weights: Vec<u8>,
) -> Result<BTreeMap<String, PackTensor>, Error> {
    lazy_tensors_while(weights, &unstopped())
}

/// The same, each asking `keep_going` before it copies anything and failing
/// at once if it answers false, so a read can stop between tensors.
pub(in crate::tts) fn lazy_tensors_while(
    weights: Vec<u8>,
    keep_going: &KeepGoing,
) -> Result<BTreeMap<String, PackTensor>, Error> {
    let weights = Arc::new(weights);
    let (header, metadata) = SafeTensors::read_metadata(&weights)
        .map_err(|why| Error::Weights(format!("SafeTensors error: {why}")))?;
    let body = size_of::<u64>() + header;
    metadata
        .tensors()
        .into_iter()
        .map(|(name, stated)| {
            let dtype = dtype_of(stated.dtype)?;
            let shape = Shape::from(stated.shape.clone());
            let (start, end) = (body + stated.data_offsets.0, body + stated.data_offsets.1);
            let (weights, declared) = (Arc::clone(&weights), shape.clone());
            let keep_going = Arc::clone(keep_going);
            let tensor = bridge::deferred(name.clone(), dtype, shape, None, move || {
                if !keep_going() {
                    return Err(PackError::ValidationError(STOPPED.to_owned()));
                }
                TensorData::try_from_bytes_vec(
                    weights[start..end].to_vec(),
                    declared.clone(),
                    dtype,
                )
                .map_err(|why| PackError::TensorBytesSizeMismatch(why.to_string()))
            });
            Ok((name, tensor))
        })
        .collect()
}

/// What a tensor drawn after the read was told to stop fails with, which
/// the loader reports as [`Error::Cancelled`] in its place.
const STOPPED: &str = "the read was stopped";

/// What burn calls a safetensors element type, as burn-store maps them.
fn dtype_of(dtype: Dtype) -> Result<DType, Error> {
    Ok(match dtype {
        Dtype::F64 => DType::F64,
        Dtype::F32 => DType::F32,
        Dtype::F16 => DType::F16,
        Dtype::BF16 => DType::BF16,
        Dtype::I64 => DType::I64,
        Dtype::I32 => DType::I32,
        Dtype::I16 => DType::I16,
        Dtype::I8 => DType::I8,
        Dtype::U64 => DType::U64,
        Dtype::U32 => DType::U32,
        Dtype::U8 => DType::U8,
        Dtype::BOOL => DType::Bool(BoolStore::Native),
        other => return Err(Error::Weights(format!("Unsupported dtype: {other:?}"))),
    })
}

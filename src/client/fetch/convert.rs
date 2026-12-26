//! Published weights rewritten as safetensors: a `PyTorch` checkpoint
//! tensor for tensor under the names it was published with, an ONNX model
//! under the names its modules had.

use std::path::Path;

use crate::client::fetch::onnx::{self, Tensor};

use pytorch_reader::{DType, PytorchReader};
use safetensors::SafeTensorError;
use safetensors::tensor::{Dtype, TensorView};

/// Writes every tensor of `checkpoint` to `to`.
///
/// # Errors
///
/// The checkpoint does not read, or `to` cannot be written.
pub fn write_safetensors(checkpoint: &Path, to: &Path) -> Result<(), String> {
    let reader = PytorchReader::new(checkpoint).map_err(|error| error.to_string())?;
    let mut held = Vec::with_capacity(reader.len());
    #[expect(
        clippy::iter_over_hash_type,
        reason = "safetensors sorts the tensors by type and name as it writes them"
    )]
    for (name, tensor) in reader.tensors() {
        let bytes = tensor.read().map_err(|error| error.to_string())?;
        held.push((
            name,
            dtype_of(tensor.dtype()),
            tensor.shape().to_vec(),
            bytes,
        ));
    }
    let mut views = Vec::with_capacity(held.len());
    for (name, dtype, shape, bytes) in &held {
        let view =
            TensorView::new(*dtype, shape.clone(), bytes).map_err(|error| error.to_string())?;
        views.push((name.as_str(), view));
    }
    safetensors::serialize_to_file(views, None, to).map_err(|error| error.to_string())
}

/// Writes every weight of the ONNX model at `model` to `to`.
///
/// # Errors
///
/// The model does not read, or `to` cannot be written.
pub fn write_onnx_weights(model: &Path, to: &Path) -> Result<(), String> {
    let model = std::fs::read(model).map_err(|error| error.to_string())?;
    let tensors = onnx::tensors(&model)?;
    let views = views(&tensors).map_err(|error| error.to_string())?;
    safetensors::serialize_to_file(views, None, to).map_err(|error| error.to_string())
}

/// Every weight of the ONNX model in `model`, as safetensors.
///
/// # Errors
///
/// The model does not read.
#[cfg(target_arch = "wasm32")]
pub fn onnx_weights(model: &[u8]) -> Result<Vec<u8>, String> {
    let tensors = onnx::tensors(model)?;
    let views = views(&tensors).map_err(|error| error.to_string())?;
    safetensors::serialize(views, None).map_err(|error| error.to_string())
}

/// Each of `tensors` as safetensors takes it, by its name.
fn views<'a>(tensors: &'a [Tensor<'a>]) -> Result<Vec<(&'a str, TensorView<'a>)>, SafeTensorError> {
    (tensors.iter())
        .map(|tensor| {
            let view = TensorView::new(Dtype::F32, tensor.shape.clone(), tensor.raw)?;
            Ok((tensor.name.as_str(), view))
        })
        .collect()
}

const fn dtype_of(dtype: DType) -> Dtype {
    match dtype {
        DType::F64 => Dtype::F64,
        DType::F32 => Dtype::F32,
        DType::F16 => Dtype::F16,
        DType::BF16 => Dtype::BF16,
        DType::I64 => Dtype::I64,
        DType::I32 => Dtype::I32,
        DType::I16 => Dtype::I16,
        DType::I8 => Dtype::I8,
        DType::U64 => Dtype::U64,
        DType::U32 => Dtype::U32,
        DType::U16 => Dtype::U16,
        DType::U8 => Dtype::U8,
        DType::Bool => Dtype::BOOL,
    }
}

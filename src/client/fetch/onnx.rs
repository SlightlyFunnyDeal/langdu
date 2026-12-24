//! The weights of a network published as ONNX, read straight off the
//! protobuf wire: every initializer of the graph, under the name its module
//! had before the export.
//!
//! An export folds a weight-normed convolution's two tensors into one and
//! names the result after nothing, so such a weight is named here after
//! the bias the same convolution takes, which keeps its module's name.

use std::collections::HashMap;

/// The fields read, by their numbers in `onnx.proto`.
const MODEL_GRAPH: u32 = 7;
const GRAPH_NODE: u32 = 1;
const GRAPH_INITIALIZER: u32 = 5;
const NODE_INPUT: u32 = 1;
const NODE_OP_TYPE: u32 = 4;
const TENSOR_DIMS: u32 = 1;
const TENSOR_DATA_TYPE: u32 = 2;
const TENSOR_NAME: u32 = 8;
const TENSOR_RAW_DATA: u32 = 9;

/// `TensorProto.DataType.FLOAT`, the only kind of weight kept.
const FLOAT: u64 = 1;

/// The kinds of field a message is made of.
const VARINT: u8 = 0;
const FIXED64: u8 = 1;
const LENGTH_DELIMITED: u8 = 2;
const FIXED32: u8 = 5;

/// The operator whose second input is a weight and third its bias.
const CONVOLUTION: &str = "Conv";
const BIAS: &str = "bias";
const WEIGHT: &str = "weight";

/// What an export wraps the network in, before every module's name.
const WRAPPER: &str = "net.";

/// One tensor of a model: its floats as they lie in the file.
#[derive(Debug, PartialEq, Eq)]
pub struct Tensor<'a> {
    /// What the module called it.
    pub name: String,
    pub shape: Vec<usize>,
    /// Little-endian `f32`.
    pub raw: &'a [u8],
}

/// Every initializer of `model`, named as its module named it.
///
/// # Errors
///
/// The bytes are not an ONNX model, a tensor is not `f32` laid out raw, or
/// one has no module to be named after.
pub fn tensors(model: &[u8]) -> Result<Vec<Tensor<'_>>, String> {
    let graph = fields(model)?
        .into_iter()
        .find_map(|(field, value)| value.bytes().filter(|_| field == MODEL_GRAPH))
        .ok_or("no graph in the model")?;
    let mut weights_by_export_name = HashMap::new();
    let mut initializers = Vec::new();
    for (field, value) in fields(graph)? {
        match (field, value.bytes()) {
            (GRAPH_NODE, Some(node)) => {
                if let Some((weight, named)) = folded_weight(node)? {
                    weights_by_export_name.insert(weight, named);
                }
            }
            (GRAPH_INITIALIZER, Some(tensor)) => initializers.push(tensor),
            _ => (),
        }
    }
    initializers
        .into_iter()
        .map(|tensor| named(initializer(tensor)?, &weights_by_export_name))
        .collect()
}

/// `tensor` under the name its module gave it, the wrapper's taken off.
fn named<'a>(
    mut tensor: Tensor<'a>,
    weights_by_export_name: &HashMap<&str, String>,
) -> Result<Tensor<'a>, String> {
    let module_name = weights_by_export_name
        .get(tensor.name.as_str())
        .unwrap_or(&tensor.name);
    let Some(bare) = module_name.strip_prefix(WRAPPER) else {
        return Err(format!("tensor {} belongs to no module", tensor.name));
    };
    tensor.name = bare.to_owned();
    Ok(tensor)
}

/// The weight a convolution takes and what it is named for, where its
/// bias has a name to go by.
fn folded_weight(node: &[u8]) -> Result<Option<(&str, String)>, String> {
    let mut inputs = Vec::new();
    let mut is_convolution = false;
    for (field, value) in fields(node)? {
        match (field, value.bytes()) {
            (NODE_INPUT, Some(input)) => inputs.push(text(input)?),
            (NODE_OP_TYPE, Some(op)) => is_convolution = op == CONVOLUTION.as_bytes(),
            _ => (),
        }
    }
    let [_, weight, bias] = inputs[..] else {
        return Ok(None);
    };
    Ok(bias
        .strip_suffix(BIAS)
        .filter(|_| is_convolution)
        .map(|module| (weight, format!("{module}{WEIGHT}"))))
}

/// One `TensorProto`, under the name the export gave it.
fn initializer(tensor: &[u8]) -> Result<Tensor<'_>, String> {
    let mut name = "";
    let mut shape = Vec::new();
    let mut kind = 0;
    let mut raw = None;
    for (field, value) in fields(tensor)? {
        match (field, value) {
            (TENSOR_NAME, Value::Bytes(bytes)) => name = text(bytes)?,
            (TENSOR_DIMS, Value::Varint(dim)) => shape.push(dim as usize),
            (TENSOR_DIMS, Value::Bytes(packed)) => {
                let mut rest = packed;
                while !rest.is_empty() {
                    shape.push(varint(&mut rest)? as usize);
                }
            }
            (TENSOR_DATA_TYPE, Value::Varint(data_type)) => kind = data_type,
            (TENSOR_RAW_DATA, Value::Bytes(bytes)) => raw = Some(bytes),
            _ => (),
        }
    }
    let floats: usize = shape.iter().product();
    match raw {
        Some(raw) if kind == FLOAT && raw.len() == floats * size_of::<f32>() => Ok(Tensor {
            name: name.to_owned(),
            shape,
            raw,
        }),
        _ => Err(format!("tensor {name} is not raw f32 of its shape")),
    }
}

/// What a field holds, of the kinds read here.
enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

impl<'a> Value<'a> {
    const fn bytes(&self) -> Option<&'a [u8]> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            Self::Varint(_) => None,
        }
    }
}

/// The fields of one message, in the order they were written, less the
/// fixed-width ones, which nothing read here is.
fn fields(mut message: &[u8]) -> Result<Vec<(u32, Value<'_>)>, String> {
    let mut read = Vec::new();
    while !message.is_empty() {
        let key = varint(&mut message)?;
        let value = match (key & 7) as u8 {
            VARINT => Value::Varint(varint(&mut message)?),
            LENGTH_DELIMITED => {
                let length = varint(&mut message)? as usize;
                Value::Bytes(taken(&mut message, length)?)
            }
            FIXED64 => {
                taken(&mut message, size_of::<u64>())?;
                continue;
            }
            FIXED32 => {
                taken(&mut message, size_of::<u32>())?;
                continue;
            }
            kind => return Err(format!("a field of kind {kind}, which ONNX has none of")),
        };
        read.push(((key >> 3) as u32, value));
    }
    Ok(read)
}

/// The next `length` bytes of `message`, which is left after them.
fn taken<'a>(message: &mut &'a [u8], length: usize) -> Result<&'a [u8], String> {
    let (head, rest) = message
        .split_at_checked(length)
        .ok_or("a field runs past the end of its message")?;
    *message = rest;
    Ok(head)
}

/// The next base-128 number of `message`, which is left after it.
fn varint(message: &mut &[u8]) -> Result<u64, String> {
    let mut number = 0;
    for (at, byte) in message.iter().enumerate().take(10) {
        number |= u64::from(byte & 0x7f) << (7 * at);
        if byte & 0x80 == 0 {
            *message = &message[at + 1..];
            return Ok(number);
        }
    }
    Err("a number without an end".to_owned())
}

fn text(bytes: &[u8]) -> Result<&str, String> {
    str::from_utf8(bytes).map_err(|_| "a name that is not UTF-8".to_owned())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const INT64: u64 = 7;

    fn number(value: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut rest = value;
        loop {
            let low = (rest & 0x7f) as u8;
            rest >>= 7;
            if rest == 0 {
                bytes.push(low);
                return bytes;
            }
            bytes.push(low | 0x80);
        }
    }

    fn varint_field(field: u32, value: u64) -> Vec<u8> {
        [number(u64::from(field) << 3), number(value)].concat()
    }

    fn bytes_field(field: u32, value: &[u8]) -> Vec<u8> {
        let key = u64::from(field) << 3 | u64::from(LENGTH_DELIMITED);
        [number(key), number(value.len() as u64), value.to_vec()].concat()
    }

    fn tensor(name: &str, dims: &[u8], kind: u64, floats: &[f32]) -> Vec<u8> {
        let raw: Vec<u8> = floats
            .iter()
            .flat_map(|float| float.to_le_bytes())
            .collect();
        let message = [
            dims.to_vec(),
            varint_field(TENSOR_DATA_TYPE, kind),
            bytes_field(TENSOR_NAME, name.as_bytes()),
            bytes_field(TENSOR_RAW_DATA, &raw),
        ]
        .concat();
        bytes_field(GRAPH_INITIALIZER, &message)
    }

    fn node(op: &str, inputs: &[&str]) -> Vec<u8> {
        let mut message: Vec<u8> = inputs
            .iter()
            .flat_map(|input| bytes_field(NODE_INPUT, input.as_bytes()))
            .collect();
        message.extend(bytes_field(NODE_OP_TYPE, op.as_bytes()));
        bytes_field(GRAPH_NODE, &message)
    }

    fn model(graph: &[Vec<u8>]) -> Vec<u8> {
        bytes_field(MODEL_GRAPH, &graph.concat())
    }

    /// A model of one convolution whose weight the export left unnamed,
    /// its dims written one a field, and an embedding with them packed.
    pub fn folded_model() -> Vec<u8> {
        let unpacked = [varint_field(TENSOR_DIMS, 1), varint_field(TENSOR_DIMS, 2)].concat();
        model(&[
            node(CONVOLUTION, &["x", "onnx::Conv_7", "net.dec.pre.bias"]),
            tensor("onnx::Conv_7", &unpacked, FLOAT, &[1.0, 2.0]),
            tensor(
                "net.dec.pre.bias",
                &varint_field(TENSOR_DIMS, 1),
                FLOAT,
                &[3.0],
            ),
            tensor(
                "net.emb.weight",
                &bytes_field(TENSOR_DIMS, &[2, 1]),
                FLOAT,
                &[4.0, 5.0],
            ),
        ])
    }

    #[test]
    fn a_folded_weight_is_named_after_the_bias_beside_it() {
        let model = folded_model();
        let read = tensors(&model).expect("a model");
        let shapes: Vec<(&str, &[usize])> = read
            .iter()
            .map(|tensor| (tensor.name.as_str(), &tensor.shape[..]))
            .collect();
        assert_eq!(
            shapes,
            [
                ("dec.pre.weight", &[1, 2][..]),
                ("dec.pre.bias", &[1]),
                ("emb.weight", &[2, 1]),
            ]
        );
        assert_eq!(
            read[0].raw,
            [1.0_f32.to_le_bytes(), 2.0_f32.to_le_bytes()].concat()
        );
    }

    #[test]
    fn a_weight_no_module_names_is_refused() {
        let orphan = model(&[
            node("MatMul", &["x", "onnx::MatMul_3"]),
            tensor(
                "onnx::MatMul_3",
                &varint_field(TENSOR_DIMS, 1),
                FLOAT,
                &[1.0],
            ),
        ]);
        let refusal = tensors(&orphan).expect_err("no module");
        assert!(refusal.contains("onnx::MatMul_3"), "{refusal}");
    }

    #[test]
    fn a_tensor_that_is_not_raw_floats_is_refused() {
        let counted = model(&[tensor(
            "net.count",
            &varint_field(TENSOR_DIMS, 1),
            INT64,
            &[1.0],
        )]);
        assert!(tensors(&counted).is_err());
        let short = model(&[tensor(
            "net.short",
            &varint_field(TENSOR_DIMS, 2),
            FLOAT,
            &[1.0],
        )]);
        assert!(tensors(&short).is_err());
    }

    #[test]
    fn bytes_that_are_no_model_are_refused() {
        assert!(tensors(b"\xff\xff\xff").is_err());
        assert!(tensors(&[]).is_err());
    }
}

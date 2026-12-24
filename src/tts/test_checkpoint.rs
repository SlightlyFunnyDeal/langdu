//! Checkpoints written out by hand, for the tests that read one.
//!
//! A real checkpoint is gigabytes and has to be fetched, so what it can prove
//! is gated behind a download. What a synthetic one proves is everything
//! about the reading of it that does not need real weights: that every
//! parameter is filled and every tensor placed, that a checkpoint arriving in
//! pieces fills what one file fills, and that a mismatch is reported rather
//! than loaded.

use burn::tensor::{DType, TensorData};
use safetensors::tensor::{Dtype, TensorView};

use crate::tts::config::{CodePredictorConfig, TalkerConfig};
use crate::tts::decoder::StackConfig;
use crate::tts::translator::TranslatorConfig;

mod speech;

pub use self::speech::speech_tokenizer_tensors;

/// A checkpoint's tensors as a test writes them: each name, and the shape
/// it is stored in.
pub type Named = Vec<(String, Vec<usize>)>;

/// A layer's two tensors under `name`: its weight, `shape` as the
/// checkpoint stores it, and its bias, as wide as `biased`.
pub fn weighted(
    name: &str,
    shape: impl Into<Vec<usize>>,
    biased: usize,
) -> [(String, Vec<usize>); 2] {
    [
        (format!("{name}.weight"), shape.into()),
        (format!("{name}.bias"), vec![biased]),
    ]
}

/// A Qwen3 text model small enough to write out by hand, in the real
/// checkpoint's own proportions.
pub fn small_translator(tied: bool) -> TranslatorConfig {
    TranslatorConfig {
        hidden_size: 16,
        num_hidden_layers: 1,
        num_attention_heads: 4,
        num_key_value_heads: 2,
        head_dim: 4,
        intermediate_size: 32,
        vocab_size: 24,
        rms_norm_eps: 1e-6,
        rope_theta: 1_000_000.0,
        max_position_embeddings: 512,
        sliding_window: None,
        use_sliding_window: false,
        tie_word_embeddings: tied,
        eos_token_id: 23,
    }
}

/// Every tensor a Qwen3 text checkpoint holds, named as it names them and
/// shaped as it stores them: outputs before inputs, which the adapter is
/// what turns around.
pub fn tensors(config: &TranslatorConfig) -> Vec<(String, Vec<usize>)> {
    let hidden = config.hidden_size;
    let mut tensors = vec![
        (
            "model.embed_tokens.weight".to_owned(),
            vec![config.vocab_size, hidden],
        ),
        ("model.norm.weight".to_owned(), vec![hidden]),
        ("lm_head.weight".to_owned(), vec![config.vocab_size, hidden]),
    ];

    tensors.extend(blocks("model.layers", &config.stack()));
    tensors
}

/// Every tensor a talker checkpoint holds, the code predictor's with it,
/// named and shaped as the 0.6B names and stores them.
pub fn talker_tensors(config: &TalkerConfig) -> Vec<(String, Vec<usize>)> {
    let hidden = config.hidden_size;
    let text = config.text_hidden_size;
    let mut tensors = vec![
        (
            "talker.model.text_embedding.weight".to_owned(),
            vec![config.text_vocab_size, text],
        ),
        (
            "talker.model.codec_embedding.weight".to_owned(),
            vec![config.vocab_size, hidden],
        ),
        ("talker.model.norm.weight".to_owned(), vec![hidden]),
        (
            "talker.codec_head.weight".to_owned(),
            vec![config.vocab_size, hidden],
        ),
        (
            "talker.text_projection.linear_fc1.weight".to_owned(),
            vec![text, text],
        ),
        (
            "talker.text_projection.linear_fc1.bias".to_owned(),
            vec![text],
        ),
        (
            "talker.text_projection.linear_fc2.weight".to_owned(),
            vec![hidden, text],
        ),
        (
            "talker.text_projection.linear_fc2.bias".to_owned(),
            vec![hidden],
        ),
    ];
    tensors.extend(blocks("talker.model.layers", &config.stack()));
    tensors.extend(predictor_tensors(&config.code_predictor));

    tensors
}

/// The code predictor's share of it: a head and an embedding per group it
/// predicts, and a stack of its own.
fn predictor_tensors(config: &CodePredictorConfig) -> Vec<(String, Vec<usize>)> {
    let mut tensors = vec![(
        "talker.code_predictor.model.norm.weight".to_owned(),
        vec![config.hidden_size],
    )];
    for group in 0..config.num_code_groups - 1 {
        let shape = vec![config.vocab_size, config.hidden_size];
        tensors.extend([
            (
                format!("talker.code_predictor.lm_head.{group}.weight"),
                shape.clone(),
            ),
            (
                format!("talker.code_predictor.model.codec_embedding.{group}.weight"),
                shape,
            ),
        ]);
    }
    tensors.extend(blocks(
        "talker.code_predictor.model.layers",
        &config.stack(),
    ));

    tensors
}

/// A decoder stack's blocks, under `prefix` and each block's index.
fn blocks(prefix: &str, stack: &StackConfig) -> Vec<(String, Vec<usize>)> {
    let attention = &stack.block.attention;
    let hidden = attention.hidden_size;
    let query = attention.num_heads * attention.head_dim;
    let keys = attention.num_key_value_heads * attention.head_dim;
    let inner = stack.block.intermediate_size;

    (0..stack.num_layers)
        .flat_map(|layer| {
            let at = |field: &str| format!("{prefix}.{layer}.{field}");
            let mut block = vec![
                (at("input_layernorm.weight"), vec![hidden]),
                (at("post_attention_layernorm.weight"), vec![hidden]),
                (at("self_attn.q_proj.weight"), vec![query, hidden]),
                (at("self_attn.k_proj.weight"), vec![keys, hidden]),
                (at("self_attn.v_proj.weight"), vec![keys, hidden]),
                (at("self_attn.o_proj.weight"), vec![hidden, query]),
                (at("mlp.gate_proj.weight"), vec![inner, hidden]),
                (at("mlp.up_proj.weight"), vec![inner, hidden]),
                (at("mlp.down_proj.weight"), vec![hidden, inner]),
            ];
            if attention.qk_norm {
                block.push((at("self_attn.q_norm.weight"), vec![attention.head_dim]));
                block.push((at("self_attn.k_norm.weight"), vec![attention.head_dim]));
            }
            if stack.block.layer_scale {
                block.push((at("self_attn_layer_scale.scale"), vec![hidden]));
                block.push((at("mlp_layer_scale.scale"), vec![hidden]));
            }
            block
        })
        .collect()
}

/// Values that differ per tensor and per element, so that a tensor loaded
/// into the wrong parameter is visible rather than coincidentally equal.
pub fn values(name: &str, count: usize) -> Vec<f32> {
    let seed = name.bytes().map(u32::from).sum::<u32>() % 97;
    (0..count)
        .map(|at| (seed as f32 + at as f32).mul_add(0.01, 0.1))
        .collect()
}

/// The named tensors as one safetensors file.
pub fn written(tensors: &[(String, Vec<usize>)]) -> Vec<u8> {
    stored(tensors, DType::F32, Dtype::F32)
}

/// The same in `bf16`, which is what the real checkpoints store.
pub fn written_in_bf16(tensors: &[(String, Vec<usize>)]) -> Vec<u8> {
    stored(tensors, DType::BF16, Dtype::BF16)
}

/// The named tensors as one file, each converted to `dtype` and declared
/// `declared`, which is that type's spelling in the header.
fn stored(tensors: &[(String, Vec<usize>)], dtype: DType, declared: Dtype) -> Vec<u8> {
    let held: Vec<(String, Vec<usize>, Vec<u8>)> = tensors
        .iter()
        .map(|(name, shape)| {
            let count = shape.iter().product();
            let bytes = TensorData::new(values(name, count), [count])
                .convert_dtype(dtype)
                .into_bytes()
                .to_vec();
            (name.clone(), shape.clone(), bytes)
        })
        .collect();
    let views: Vec<(&str, TensorView<'_>)> = held
        .iter()
        .map(|(name, shape, bytes)| {
            (
                name.as_str(),
                TensorView::new(declared, shape.clone(), bytes).expect("a tensor"),
            )
        })
        .collect();

    safetensors::serialize(views, None).expect("a safetensors file")
}

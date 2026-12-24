//! What a checkpoint calls its tensors, and what this module calls them.
//!
//! Three checkpoints are read here and every one of them names its tensors
//! for the reference implementation's module tree. Mapping those names onto
//! burn's is declared rather than performed: these tables are the whole of
//! it, and a name no table claims is a tensor with nowhere to go, which the
//! loader refuses rather than passes over.

/// Where the talker's text vocabulary loads, which the rename table below
/// is what puts it at.
pub(super) const TEXT_EMBEDDING: &str = "talker.text_embedding.";

/// Checkpoint tensor names, rewritten to the paths the modules use.
///
/// Every pattern is anchored or suffixed so that no two can claim the same
/// name, which is what lets them be applied in any order to a name already
/// partly rewritten.
pub(super) const RENAMES: &[(&str, &str)] = &[
    (
        r"^talker\.code_predictor\.model\.codec_embedding\.",
        "code_predictor.group_embeddings.",
    ),
    (
        r"^talker\.code_predictor\.lm_head\.",
        "code_predictor.group_heads.",
    ),
    (
        r"^talker\.code_predictor\.model\.layers\.",
        "code_predictor.stack.blocks.",
    ),
    (
        r"^talker\.code_predictor\.model\.norm\.weight$",
        "code_predictor.output_norm.gamma",
    ),
    (r"^talker\.model\.text_embedding\.", TEXT_EMBEDDING),
    (
        r"^talker\.text_projection\.linear_fc1\.",
        "talker.text_projection_in.",
    ),
    (
        r"^talker\.text_projection\.linear_fc2\.",
        "talker.text_projection_out.",
    ),
    (
        r"^talker\.model\.codec_embedding\.",
        "talker.codec_embedding.",
    ),
    (r"^talker\.model\.layers\.", "talker.stack.blocks."),
    (r"^talker\.model\.norm\.weight$", "talker.output_norm.gamma"),
];

/// Qwen3 text checkpoint tensor names, rewritten to the paths the model uses.
///
/// `lm_head.weight` is renamed rather than excused, because whether it is read
/// is the checkpoint's own to say: a model whose `tie_word_embeddings` is set
/// scores against the embedding, and the copy the file also carries is then
/// deliberately unread.
pub(super) const TRANSLATOR_RENAMES: &[(&str, &str)] = &[
    (r"^model\.embed_tokens\.", "embedding."),
    (r"^model\.layers\.", "stack.blocks."),
    (r"^model\.norm\.weight$", "norm.gamma"),
    (r"^lm_head\.", TIED_HEAD),
];

/// Where a checkpoint's own output matrix lands.
pub(super) const TIED_HEAD: &str = "head.";

/// Renames shared by every stack of decoder blocks, whichever checkpoint the
/// blocks came from. Naming them once is what keeps the two tables from
/// drifting apart when a field of `DecoderBlock` is renamed.
pub(super) const BLOCK_RENAMES: &[(&str, &str)] = &[
    (r"\.input_layernorm\.weight$", ".attention_norm.gamma"),
    (
        r"\.self_attn\.q_norm\.weight$",
        ".attention.query_norm.gamma",
    ),
    (r"\.self_attn\.k_norm\.weight$", ".attention.key_norm.gamma"),
    (r"\.post_attention_layernorm\.weight$", ".mlp_norm.gamma"),
    (r"\.self_attn\.q_proj\.", ".attention.query."),
    (r"\.self_attn\.k_proj\.", ".attention.key."),
    (r"\.self_attn\.v_proj\.", ".attention.value."),
    (r"\.self_attn\.o_proj\.", ".attention.output."),
    (r"\.self_attn_layer_scale\.scale$", ".attention_scale"),
    (r"\.mlp_layer_scale\.scale$", ".mlp_scale"),
    (r"\.mlp\.gate_proj\.", ".gate."),
    (r"\.mlp\.up_proj\.", ".up."),
    (r"\.mlp\.down_proj\.", ".down."),
];

/// Speech tokenizer tensor names, rewritten to the paths the modules use.
///
/// The checkpoint stores the waveform stages as one flat sequence whose
/// indices also count the convolutions on either side of them, so each stage
/// is named individually rather than by a pattern: a regex cannot subtract one
/// from a number it matched. That fixes the table at four stages of three
/// residual blocks, while the model derives both counts from the
/// configuration. A checkpoint shaped otherwise fails loudly rather than
/// quietly — its stages land on paths no parameter has, and the parameters it
/// never reached go unfilled, so both halves of the mismatch are reported.
pub(super) const TOKENIZER_RENAMES: &[(&str, &str)] = &[
    (
        r"^decoder\.quantizer\.rvq_first\.output_proj\.",
        "dequantizer.semantic.output.",
    ),
    (
        r"^decoder\.quantizer\.rvq_rest\.output_proj\.",
        "dequantizer.residual.output.",
    ),
    (
        r"^decoder\.quantizer\.rvq_first\.vq\.layers\.",
        "dequantizer.semantic.codebooks.",
    ),
    (
        r"^decoder\.quantizer\.rvq_rest\.vq\.layers\.",
        "dequantizer.residual.codebooks.",
    ),
    (r"\._codebook\.", "."),
    (r"^decoder\.pre_conv\.conv\.", "input."),
    (
        r"^decoder\.pre_transformer\.input_proj\.",
        "pre_transformer.input_projection.",
    ),
    (
        r"^decoder\.pre_transformer\.output_proj\.",
        "pre_transformer.output_projection.",
    ),
    (
        r"^decoder\.pre_transformer\.norm\.weight$",
        "pre_transformer.norm.gamma",
    ),
    (
        r"^decoder\.pre_transformer\.layers\.",
        "pre_transformer.stack.blocks.",
    ),
    (
        r"^decoder\.upsample\.(\d+)\.0\.conv\.",
        "vocoder.upsamples.$1.upsample.",
    ),
    (
        r"^decoder\.upsample\.(\d+)\.1\.dwconv\.conv\.",
        "vocoder.upsamples.$1.refine.depthwise.",
    ),
    (
        r"^decoder\.upsample\.(\d+)\.1\.pwconv1\.",
        "vocoder.upsamples.$1.refine.expand.",
    ),
    (
        r"^decoder\.upsample\.(\d+)\.1\.pwconv2\.",
        "vocoder.upsamples.$1.refine.contract.",
    ),
    (
        r"^decoder\.upsample\.(\d+)\.1\.norm\.weight$",
        "vocoder.upsamples.$1.refine.norm.gamma",
    ),
    (
        r"^decoder\.upsample\.(\d+)\.1\.norm\.bias$",
        "vocoder.upsamples.$1.refine.norm.beta",
    ),
    (
        r"^decoder\.upsample\.(\d+)\.1\.gamma$",
        "vocoder.upsamples.$1.refine.gamma",
    ),
    (r"^decoder\.decoder\.0\.conv\.", "vocoder.input."),
    (r"^decoder\.decoder\.1\.", "vocoder.stages.0."),
    (r"^decoder\.decoder\.2\.", "vocoder.stages.1."),
    (r"^decoder\.decoder\.3\.", "vocoder.stages.2."),
    (r"^decoder\.decoder\.4\.", "vocoder.stages.3."),
    (r"^decoder\.decoder\.5\.", "vocoder.activation."),
    (r"^decoder\.decoder\.6\.conv\.", "vocoder.output."),
    (r"\.block\.0\.", ".activation."),
    (r"\.block\.1\.conv\.", ".upsample."),
    (r"\.block\.2\.", ".residuals.0."),
    (r"\.block\.3\.", ".residuals.1."),
    (r"\.block\.4\.", ".residuals.2."),
    (r"\.act1\.", ".first."),
    (r"\.act2\.", ".second."),
    (r"\.conv1\.conv\.", ".dilated."),
    (r"\.conv2\.conv\.", ".mix."),
];

/// Speech tokenizer tensors this module deliberately leaves unread.
///
/// The encoder turns recorded audio into tokens, which is what cloning a voice
/// needs rather than speaking with one; the quantizer's input projections
/// belong to that direction too. Naming them is what lets everything else in
/// the checkpoint stay strictly accounted for.
///
/// These excuse a tensor from being placed; nothing excuses a parameter from
/// being filled, so a rename that goes wrong still fails. Whoever implements
/// the encoder must delete its entry here rather than inherit it, or its
/// tensors will be forgiven the placement they then need.
pub(super) const TOKENIZER_UNREAD: &[&str] = &[
    "encoder.",
    "decoder.quantizer.rvq_first.input_proj.",
    "decoder.quantizer.rvq_rest.input_proj.",
];

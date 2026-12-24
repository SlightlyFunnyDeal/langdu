//! The speech tokenizer's checkpoint, its decoder half written out by hand.

use super::{Named, blocks, weighted};
use crate::tts::config::{SpeechTokenizerConfig, VocoderConfig};

/// Every tensor of a speech tokenizer checkpoint's decoder half, named and
/// shaped as the 12Hz tokenizer names and stores them, with the quantizer's
/// two input projections the decoder leaves unread. The encoder half is not
/// written: nothing reads it.
pub fn speech_tokenizer_tensors(config: &SpeechTokenizerConfig) -> Named {
    let decoder = &config.decoder;
    let (latent, quantized) = (decoder.latent_dim, decoder.quantizer_dim);
    let mut tensors = dequantizer_tensors(config);
    tensors.extend(weighted(
        "decoder.pre_conv.conv",
        [latent, quantized, 3],
        latent,
    ));
    tensors.extend(pre_transformer_tensors(decoder));
    tensors.extend(upsample_tensors(decoder));
    tensors.extend(vocoder_tensors(decoder));
    tensors
}

/// The codebooks of both groups, and the projections either side of them.
fn dequantizer_tensors(config: &SpeechTokenizerConfig) -> Named {
    let decoder = &config.decoder;
    let (entries, width) = (decoder.codebook_size, config.encoder.codebook_dim);
    let semantic = decoder.num_semantic_quantizers;
    let mut tensors = Vec::new();
    for (group, codebooks) in [
        ("rvq_first", semantic),
        ("rvq_rest", decoder.num_quantizers - semantic),
    ] {
        let at = |field: &str| format!("decoder.quantizer.{group}.{field}");
        for codebook in 0..codebooks {
            let book = |field: &str| at(&format!("vq.layers.{codebook}._codebook.{field}"));
            tensors.push((book("cluster_usage"), vec![entries]));
            tensors.push((book("embedding_sum"), vec![entries, width]));
        }
        tensors.push((
            at("output_proj.weight"),
            vec![decoder.quantizer_dim, width, 1],
        ));
        tensors.push((
            at("input_proj.weight"),
            vec![width, decoder.quantizer_dim, 1],
        ));
    }
    tensors
}

/// The transformer between the codebooks and the vocoder.
fn pre_transformer_tensors(decoder: &VocoderConfig) -> Named {
    let (latent, hidden) = (decoder.latent_dim, decoder.hidden_size);
    let at = |field: &str| format!("decoder.pre_transformer.{field}");
    let mut tensors = vec![(at("norm.weight"), vec![hidden])];
    tensors.extend(weighted(&at("input_proj"), [hidden, latent], hidden));
    tensors.extend(weighted(&at("output_proj"), [latent, hidden], latent));
    tensors.extend(blocks(&at("layers"), &decoder.stack()));
    tensors
}

/// The frame-rate upsamplings, each a transposed convolution and a
/// `ConvNeXt` block.
fn upsample_tensors(decoder: &VocoderConfig) -> Named {
    let latent = decoder.latent_dim;
    let mut tensors = Vec::new();
    for (stage, &ratio) in decoder.upsampling_ratios.iter().enumerate() {
        let at = |field: &str| format!("decoder.upsample.{stage}.{field}");
        tensors.extend(weighted(&at("0.conv"), [latent, latent, ratio], latent));
        tensors.extend(weighted(&at("1.dwconv.conv"), [latent, 1, 7], latent));
        tensors.extend(weighted(&at("1.norm"), [latent], latent));
        tensors.push((at("1.gamma"), vec![latent]));
        tensors.extend(weighted(&at("1.pwconv1"), [4 * latent, latent], 4 * latent));
        tensors.extend(weighted(&at("1.pwconv2"), [latent, 4 * latent], latent));
    }
    tensors
}

/// The waveform stages between the convolutions in and out, numbered as the
/// checkpoint numbers them: one sequence, the convolutions around the stages
/// counted in it.
fn vocoder_tensors(decoder: &VocoderConfig) -> Named {
    let at = |index: usize, field: &str| format!("decoder.decoder.{index}.{field}");
    let channels = decoder.channels();
    let stages = decoder.upsample_rates.len();
    let narrowest = channels[stages];
    let mut tensors = weighted(
        &at(0, "conv"),
        [channels[0], decoder.latent_dim, 7],
        channels[0],
    )
    .to_vec();
    for (stage, &stride) in decoder.upsample_rates.iter().enumerate() {
        let prefix = format!("decoder.decoder.{}", stage + 1);
        tensors.extend(waveform_stage(
            &prefix,
            channels[stage],
            channels[stage + 1],
            stride,
        ));
    }
    tensors.push((at(stages + 1, "alpha"), vec![narrowest]));
    tensors.push((at(stages + 1, "beta"), vec![narrowest]));
    tensors.extend(weighted(&at(stages + 2, "conv"), [1, narrowest, 7], 1));
    tensors
}

/// One waveform stage: a snake, a transposed convolution twice its stride
/// long, and three residual blocks.
fn waveform_stage(prefix: &str, wide: usize, narrow: usize, stride: usize) -> Named {
    let mut tensors = vec![
        (format!("{prefix}.block.0.alpha"), vec![wide]),
        (format!("{prefix}.block.0.beta"), vec![wide]),
    ];
    tensors.extend(weighted(
        &format!("{prefix}.block.1.conv"),
        [wide, narrow, 2 * stride],
        narrow,
    ));
    for block in 2..=4 {
        let at = |field: &str| format!("{prefix}.block.{block}.{field}");
        for snake in ["act1.alpha", "act1.beta", "act2.alpha", "act2.beta"] {
            tensors.push((at(snake), vec![narrow]));
        }
        tensors.extend(weighted(&at("conv1.conv"), [narrow, narrow, 7], narrow));
        tensors.extend(weighted(&at("conv2.conv"), [narrow, narrow, 1], narrow));
    }
    tensors
}

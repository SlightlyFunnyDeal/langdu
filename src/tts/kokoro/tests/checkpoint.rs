//! A Kokoro checkpoint written out by hand: every tensor the real one has,
//! under its name and in its layout, a few channels wide.
//!
//! Where the loader reads a count off the file or the configuration, the
//! count is trimmed: one text convolution and one duration layer, two
//! decode blocks (the second doubling), and one residual block of two
//! dilations after each of two upsamplings. Where the code fixes one, as
//! the three dilations of the excitation's blocks, it is kept.

use crate::tts::test_checkpoint::{Named, weighted};

/// The ALBERT's widths: its embedding, its hidden stream, its feed-forward
/// layer, and the positions it reaches.
const EMBEDDED: usize = 4;
const HIDDEN: usize = 8;
const FEED: usize = 8;
pub(super) const POSITIONS: usize = 16;

/// Symbols the embeddings have rows for, as the real checkpoint's.
const SYMBOLS: usize = 178;

/// The predictor's width, the text encoder's, and a style half's.
const PREDICTOR: usize = 8;
const TEXT: usize = 4;
pub(super) const STYLE: usize = 4;

/// Frames a phoneme may last, at most.
pub(super) const LONGEST: usize = 2;

/// The decoder's width, its residual's, and the generator's before its
/// first upsampling.
const DECODER: usize = 8;
const RESIDUAL: usize = 2;
const GENERATOR: usize = 8;

/// The spectrum's channels: a magnitude and a phase for each of the three
/// bins an `n_fft` of four has.
const SPECTRUM: usize = 6;

/// Harmonics the excitation is mixed from.
const HARMONICS: usize = 2;

/// Every tensor of the voice the configuration in `tests.rs` describes.
pub(super) fn tensors() -> Named {
    let mut tensors = albert();
    tensors.extend(linear("bert_encoder.module", PREDICTOR, HIDDEN));
    tensors.extend(text_encoder());
    tensors.extend(predictor());
    tensors.extend(decoder());
    tensors.extend(generator());
    tensors
}

/// A weight and a bias, the weight's outputs first.
fn linear(name: &str, out: usize, within: usize) -> Named {
    weighted(name, [out, within], out).to_vec()
}

fn layer_norm(name: &str, width: usize) -> Named {
    ["weight", "bias"]
        .map(|part| (format!("{name}.{part}"), vec![width]))
        .to_vec()
}

/// A convolution stored as a weight-norm pair, `kernel` as a convolution
/// stores it: outputs first, or inputs first for a transposed one. The
/// length is one per channel of that first dimension.
fn normed(name: &str, kernel: [usize; 3], bias: Option<usize>) -> Named {
    let mut tensors = vec![
        (format!("{name}.weight_v"), kernel.to_vec()),
        (format!("{name}.weight_g"), vec![kernel[0], 1, 1]),
    ];
    tensors.extend(bias.map(|width| (format!("{name}.bias"), vec![width])));
    tensors
}

/// A bidirectional LSTM of one layer, `hidden` wide each way.
fn lstm(name: &str, within: usize, hidden: usize) -> Named {
    let gates = 4 * hidden;
    ["", "_reverse"]
        .into_iter()
        .flat_map(|direction| {
            let at = |part: &str| format!("{name}.{part}_l0{direction}");
            [
                (at("weight_ih"), vec![gates, within]),
                (at("weight_hh"), vec![gates, hidden]),
                (at("bias_ih"), vec![gates]),
                (at("bias_hh"), vec![gates]),
            ]
        })
        .collect()
}

/// The two halves of a style's steering: a scale and a shift for each of
/// `channels`.
fn steered(name: &str, channels: usize) -> Named {
    linear(&format!("{name}.fc"), 2 * channels, STYLE)
}

fn albert() -> Named {
    let embeddings = "bert.module.embeddings";
    let layer = "bert.module.encoder.albert_layer_groups.0.albert_layers.0";
    let mut tensors = vec![
        (
            format!("{embeddings}.word_embeddings.weight"),
            vec![SYMBOLS, EMBEDDED],
        ),
        (
            format!("{embeddings}.position_embeddings.weight"),
            vec![POSITIONS, EMBEDDED],
        ),
        (
            format!("{embeddings}.token_type_embeddings.weight"),
            vec![2, EMBEDDED],
        ),
    ];
    tensors.extend(layer_norm(&format!("{embeddings}.LayerNorm"), EMBEDDED));
    tensors.extend(layer_norm(&format!("{layer}.attention.LayerNorm"), HIDDEN));
    tensors.extend(layer_norm(
        &format!("{layer}.full_layer_layer_norm"),
        HIDDEN,
    ));
    tensors.extend(linear(
        "bert.module.encoder.embedding_hidden_mapping_in",
        HIDDEN,
        EMBEDDED,
    ));
    for part in ["query", "key", "value", "dense"] {
        tensors.extend(linear(&format!("{layer}.attention.{part}"), HIDDEN, HIDDEN));
    }
    tensors.extend(linear(&format!("{layer}.ffn"), FEED, HIDDEN));
    tensors.extend(linear(&format!("{layer}.ffn_output"), HIDDEN, FEED));
    // Read by nothing, and held by the real checkpoint all the same.
    tensors.extend(linear("bert.module.pooler", HIDDEN, HIDDEN));
    tensors
}

fn text_encoder() -> Named {
    let mut tensors = vec![(
        "text_encoder.module.embedding.weight".to_owned(),
        vec![SYMBOLS, TEXT],
    )];
    tensors.extend(normed(
        "text_encoder.module.cnn.0.0",
        [TEXT, TEXT, 5],
        Some(TEXT),
    ));
    for part in ["gamma", "beta"] {
        tensors.push((format!("text_encoder.module.cnn.0.1.{part}"), vec![TEXT]));
    }
    tensors.extend(lstm("text_encoder.module.lstm", TEXT, TEXT / 2));
    tensors
}

/// The duration encoder, the durations, and the pitch and energy contours.
fn predictor() -> Named {
    let styled = PREDICTOR + STYLE;
    let half = PREDICTOR / 2;
    let mut tensors = lstm("predictor.module.text_encoder.lstms.0", styled, half);
    tensors.extend(steered("predictor.module.text_encoder.lstms.1", PREDICTOR));
    tensors.extend(lstm("predictor.module.lstm", styled, half));
    tensors.extend(linear(
        "predictor.module.duration_proj.linear_layer",
        LONGEST,
        PREDICTOR,
    ));
    tensors.extend(lstm("predictor.module.shared", styled, half));
    for contour in ["F0", "N"] {
        let block = |at: usize| format!("predictor.module.{contour}.{at}");
        tensors.extend(ada_in_block(&block(0), PREDICTOR, PREDICTOR, false));
        tensors.extend(ada_in_block(&block(1), PREDICTOR, half, true));
        tensors.extend(ada_in_block(&block(2), half, half, false));
        tensors.extend(weighted(
            &format!("predictor.module.{contour}_proj"),
            [1, half, 1],
            1,
        ));
    }
    tensors
}

/// A residual block steered by the style, from `within` channels to `out`,
/// with a pointwise shortcut where the two differ and a depthwise
/// transposed convolution where it doubles the frames.
fn ada_in_block(name: &str, within: usize, out: usize, is_doubling: bool) -> Named {
    let at = |part: &str| format!("{name}.{part}");
    let mut tensors = steered(&at("norm1"), within);
    tensors.extend(normed(&at("conv1"), [out, within, 3], Some(out)));
    tensors.extend(steered(&at("norm2"), out));
    tensors.extend(normed(&at("conv2"), [out, out, 3], Some(out)));
    if within != out {
        tensors.extend(normed(&at("conv1x1"), [out, within, 1], None));
    }
    if is_doubling {
        tensors.extend(normed(&at("pool"), [within, 1, 3], Some(within)));
    }
    tensors
}

/// The decoder up to the generator: the contours halved to the frame rate,
/// the residual of the text's features, and the blocks they are fed to.
fn decoder() -> Named {
    let fed = DECODER + RESIDUAL + 2;
    let mut tensors = normed("decoder.module.F0_conv", [1, 1, 3], Some(1));
    tensors.extend(normed("decoder.module.N_conv", [1, 1, 3], Some(1)));
    tensors.extend(normed(
        "decoder.module.asr_res.0",
        [RESIDUAL, TEXT, 1],
        Some(RESIDUAL),
    ));
    tensors.extend(ada_in_block(
        "decoder.module.encode",
        TEXT + 2,
        DECODER,
        false,
    ));
    tensors.extend(ada_in_block("decoder.module.decode.0", fed, DECODER, false));
    tensors.extend(ada_in_block(
        "decoder.module.decode.1",
        fed,
        GENERATOR,
        true,
    ));
    tensors
}

/// Two upsamplings, each by two, halving the channels; the excitation
/// brought to each one's rate; and the convolution out to the spectrum.
fn generator() -> Named {
    let prefix = "decoder.module.generator";
    let mut tensors = linear(&format!("{prefix}.m_source.l_linear"), 1, HARMONICS);
    let mut channels = GENERATOR;
    for (at, excitation_kernel) in [4, 1].into_iter().enumerate() {
        let out = channels / 2;
        tensors.extend(normed(
            &format!("{prefix}.ups.{at}"),
            [channels, out, 4],
            Some(out),
        ));
        tensors.extend(weighted(
            &format!("{prefix}.noise_convs.{at}"),
            [out, SPECTRUM, excitation_kernel],
            out,
        ));
        tensors.extend(snake_block(&format!("{prefix}.noise_res.{at}"), out, 3));
        tensors.extend(snake_block(&format!("{prefix}.resblocks.{at}"), out, 2));
        channels = out;
    }
    tensors.extend(normed(
        &format!("{prefix}.conv_post"),
        [SPECTRUM, channels, 7],
        Some(SPECTRUM),
    ));
    tensors
}

/// A residual block of snakes, one layer for each of `dilations`.
fn snake_block(name: &str, channels: usize, dilations: usize) -> Named {
    let mut tensors = Vec::new();
    for at in 0..dilations {
        for side in [1, 2] {
            let part = |part: &str| format!("{name}.{part}{side}.{at}");
            tensors.extend(steered(&part("adain"), channels));
            tensors.push((part("alpha"), vec![1, channels, 1]));
            tensors.extend(normed(
                &part("convs"),
                [channels, channels, 3],
                Some(channels),
            ));
        }
    }
    tensors
}

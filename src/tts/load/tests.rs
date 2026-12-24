//! What the loader promises, against checkpoints written out by hand.

use burn::store::{ModuleStore, SafetensorsStore, bridge};

use super::*;
use crate::tts::fixture::{small_config, small_speech_config};
use crate::tts::test_checkpoint::{
    small_translator, speech_tokenizer_tensors, talker_tensors, tensors, values, written,
    written_in_bf16,
};
use crate::tts::test_support::assert_close;

/// A header read once hands back what burn-store reads from the same file:
/// every name, dtype, shape and byte, stored wide or narrow.
#[test]
fn a_header_read_once_reads_what_the_store_reads() {
    let named = tensors(&small_translator(false));
    for file in [written(&named), written_in_bf16(&named)] {
        let mut store = SafetensorsStore::from_bytes(Some(file.clone()));
        let mut stored = store.get_all_tensors().expect("a checkpoint").clone();
        let read = lazy_tensors(file).expect("a checkpoint");

        assert_eq!(
            read.keys().collect::<Vec<_>>(),
            stored.keys().collect::<Vec<_>>()
        );
        for (name, tensor) in read {
            let other = stored.remove(&name).expect("the store holds it");
            assert_eq!(
                (tensor.dtype, &tensor.shape),
                (other.dtype, &other.shape),
                "{name}"
            );
            assert_eq!(
                tensor.into_bytes().expect("drawn")[..],
                other.into_bytes().expect("drawn")[..],
                "{name}"
            );
        }
    }
}

/// A checkpoint arriving in pieces fills the model the whole of it does,
/// which is what lets the 1.7B's two files be read one at a time.
#[test]
fn shards_fill_what_one_file_fills() {
    let device = Device::flex();
    let config = small_translator(false);
    let tensors = tensors(&config);
    let (first, rest) = tensors.split_at(4);

    let whole = TextModel::load(&config, [written(&tensors)], &unstopped(), &device)
        .expect("one file fills the model");
    let sharded = TextModel::load(
        &config,
        [written(first), written(rest)],
        &unstopped(),
        &device,
    )
    .expect("two shards fill the model");

    let mut state = config.stack().state(8, &device);
    let mut stepped = config.stack().state(8, &device);
    let asked = Tensor::<1, Int>::from_ints([1, 2, 3].as_slice(), &device).reshape([1, 3]);
    assert_close(
        whole.forward(asked.clone(), &mut state),
        sharded.forward(asked, &mut stepped),
        1e-6,
    );
}

/// A shard that supplies nothing is not the same as a checkpoint that
/// lacks a tensor: the accounting waits for the last of them.
#[test]
fn a_parameter_no_shard_holds_is_missing() {
    let device = Device::flex();
    let config = small_translator(false);
    let mut tensors = tensors(&config);
    tensors.retain(|(name, _)| name != "model.norm.weight");

    let error = TextModel::load(&config, [written(&tensors)], &unstopped(), &device)
        .expect_err("a parameter is unfilled");

    let Error::Mismatch { missing, unused } = error else {
        panic!("expected a mismatch");
    };
    assert_eq!(missing, ["norm.gamma"]);
    assert!(unused.is_empty(), "{unused:?}");
}

/// `tie_word_embeddings` says the head reads the embedding's own rows, so
/// the copy the file carries beside it is deliberately unread rather than
/// a tensor with nowhere to go.
#[test]
fn a_tied_checkpoint_leaves_its_own_head_unread() {
    let device = Device::flex();
    let tied = small_translator(true);
    let tensors = tensors(&tied);

    let model = TextModel::load(&tied, [written(&tensors)], &unstopped(), &device)
        .expect("the head is tied, not missing");

    assert_eq!(model.vocabulary(), tied.vocab_size);
}

/// An untied model has nothing to fall back on, so the same file without
/// its head is a checkpoint that does not match.
#[test]
fn an_untied_model_without_a_head_is_a_mismatch() {
    let device = Device::flex();
    let config = small_translator(false);
    let mut tensors = tensors(&config);
    tensors.retain(|(name, _)| name != "lm_head.weight");

    let error = TextModel::load(&config, [written(&tensors)], &unstopped(), &device)
        .expect_err("no head to fill");

    assert!(matches!(error, Error::Mismatch { .. }), "{error}");
}

#[test]
fn a_parameter_holds_what_its_checkpoint_wrote() {
    let device = Device::flex();
    let config = small_translator(false);
    let file = written(&tensors(&config));
    let wrote = values("model.norm.weight", config.hidden_size);

    let model =
        TextModel::load(&config, [file], &unstopped(), &device).expect("the file fills the model");
    let norm = model
        .collect(None, None, false)
        .into_iter()
        .find(|tensor| tensor.name == "norm.gamma")
        .expect("the model has a final norm");
    let norm = bridge::into_data(norm).expect("the norm reads");
    assert_eq!(norm.try_to_vec::<f32>().expect("f32 values"), wrote);
}

/// The committed speech tokenizer with the real one's four waveform stages,
/// which is the count the rename table names one by one.
fn four_stages() -> SpeechTokenizerConfig {
    let mut config = small_speech_config();
    config.decoder.upsample_rates = vec![2; 4];
    config.decode_upsample_rate = config.decoder.upsample_factor();
    config
}

/// The decoder's last stage sits at the end of the checkpoint's one
/// sequence, which is the stretch of the table each stage is named in.
#[test]
fn a_speech_tokenizer_of_four_stages_fills_from_its_checkpoint() {
    let config = four_stages();
    let file = written(&speech_tokenizer_tensors(&config));
    let wrote = values("decoder.decoder.4.block.4.conv2.conv.bias", 1);

    let tokenizer = SpeechTokenizer::load(&config, file, &unstopped(), &Device::flex())
        .expect("the checkpoint fills the decoder");

    let bias = tokenizer
        .collect(None, None, false)
        .into_iter()
        .find(|tensor| tensor.name == "vocoder.stages.3.residuals.2.mix.bias")
        .expect("the last stage has a last residual block");
    let bias = bridge::into_data(bias).expect("the bias reads");
    assert_eq!(bias.try_to_vec::<f32>().expect("f32 values"), wrote);
}

/// A tokenizer of two stages is one the table was not written for: the
/// activation and convolution after its stages land where the table puts a
/// third and fourth stage, and what they were meant to fill goes unfilled.
#[test]
fn a_speech_tokenizer_of_other_than_four_stages_is_a_mismatch_both_ways() {
    let config = small_speech_config();
    let file = written(&speech_tokenizer_tensors(&config));

    let error = SpeechTokenizer::load(&config, file, &unstopped(), &Device::flex())
        .expect_err("the table names four stages");

    let Error::Mismatch {
        mut missing,
        mut unused,
    } = error
    else {
        panic!("expected a mismatch");
    };
    missing.sort();
    unused.sort();
    assert_eq!(
        missing,
        [
            "vocoder.activation.alpha",
            "vocoder.activation.beta",
            "vocoder.output.bias",
            "vocoder.output.weight",
        ]
    );
    assert_eq!(
        unused,
        [
            "vocoder.stages.2.alpha",
            "vocoder.stages.2.beta",
            "vocoder.stages.3.conv.bias",
            "vocoder.stages.3.conv.weight",
        ]
    );
}

#[test]
fn a_speech_tokenizer_checkpoint_short_a_tensor_is_reported() {
    let config = four_stages();
    let mut tensors = speech_tokenizer_tensors(&config);
    tensors.retain(|(name, _)| name != "decoder.decoder.3.block.0.alpha");

    let error = SpeechTokenizer::load(&config, written(&tensors), &unstopped(), &Device::flex())
        .expect_err("a parameter is unfilled");

    let Error::Mismatch { missing, unused } = error else {
        panic!("expected a mismatch");
    };
    assert_eq!(missing, ["vocoder.stages.2.activation.alpha"]);
    assert!(unused.is_empty(), "{unused:?}");
}

/// The CPU computes in half precision, so the table stays narrow there.
#[test]
fn the_cpu_keeps_the_text_vocabulary_narrow() {
    assert_eq!(Narrowing::for_device(&Device::flex()), Narrowing::Kept);
}

/// The same, through the whole load of a `bf16` talker checkpoint: its
/// renames, both adapters, and the parameter each tensor lands in, spelled
/// as the checkpoint and the module tree spell them rather than through the
/// constants the adapter matches on.
#[test]
fn the_text_vocabulary_loads_as_narrowing_says_through_the_load() {
    let mut config = small_config();
    config.talker.text_vocab_size = 64;

    for (narrowing, table) in [(Narrowing::Kept, NARROW), (Narrowing::Widened, DType::F32)] {
        let file = written_in_bf16(&talker_tensors(&config.talker));
        let model = Qwen3Tts::load(&config, file, narrowing, &unstopped(), &Device::flex())
            .expect("the checkpoint fills the model");

        let loaded = model.collect(None, None, false);
        let dtype = |path: &str| {
            loaded
                .iter()
                .find(|tensor| tensor.name == path)
                .map(|tensor| tensor.dtype)
        };
        assert_eq!(
            dtype("talker.text_embedding.weight"),
            Some(table),
            "{narrowing:?}"
        );
        assert_eq!(
            dtype("talker.codec_embedding.weight"),
            Some(DType::F32),
            "{narrowing:?}"
        );
    }
}

/// The fixture checkpoint with the embedding's stated shape rewritten to
/// `shape`, its length prefix and data left as they were.
fn misstating_the_embedding(shape: &str) -> (TranslatorConfig, Vec<u8>) {
    const LENGTH: usize = size_of::<u64>();
    let config = small_translator(false);
    let mut file = written(&tensors(&config));
    let stated: [u8; LENGTH] = file[..LENGTH].try_into().expect("a length");
    let ends = usize::try_from(u64::from_le_bytes(stated)).expect("a header") + LENGTH;
    let json = String::from_utf8(file[LENGTH..ends].to_vec()).expect("utf-8");
    let rewritten = json.replacen("\"shape\":[24,16]", &format!("\"shape\":{shape}"), 1);
    assert_ne!(rewritten, json, "the fixture holds the embedding");
    file.splice(LENGTH..ends, rewritten.bytes());
    (config, file)
}

/// A tensor whose range is not the size its shape implies is a header that
/// does not describe its own file, which the reading refuses rather than
/// filling a parameter from whatever bytes are at that offset.
#[test]
fn a_tensor_whose_range_is_not_its_shape_is_refused() {
    let (config, file) = misstating_the_embedding("[24,17]");

    let error =
        TextModel::load(&config, [file], &unstopped(), &Device::flex()).expect_err("it disagrees");

    assert!(matches!(error, Error::Weights(_)), "{error}");
}

/// A shape whose product would not fit is refused rather than wrapping.
#[test]
fn a_shape_that_could_not_be_addressed_is_refused() {
    let (config, file) = misstating_the_embedding("[9223372036854775807,9223372036854775807]");

    let error = TextModel::load(&config, [file], &unstopped(), &Device::flex())
        .expect_err("it cannot be read");

    assert!(matches!(error, Error::Weights(_)), "{error}");
}

/// A tensor drawn once the read was told to stop copies nothing and fails,
/// which is what lets a quit land between tensors rather than files.
#[test]
fn a_tensor_drawn_after_the_read_was_stopped_is_refused() {
    let file = written(&tensors(&small_translator(false)));
    let stopped: KeepGoing = Arc::new(|| false);

    let refused = lazy_tensors_while(file.clone(), &stopped).expect("a checkpoint");
    let drawn = lazy_tensors(file).expect("a checkpoint");

    for (name, tensor) in refused {
        assert!(tensor.into_bytes().is_err(), "{name} was read");
    }
    for (name, tensor) in drawn {
        assert!(tensor.into_bytes().is_ok(), "{name} was not read");
    }
}

/// A load told to stop says so, rather than reporting the tensors it
/// refused as a checkpoint that does not fit.
#[test]
fn a_load_told_to_stop_is_cancelled() {
    let config = small_translator(false);
    let file = written(&tensors(&config));
    let stopped: KeepGoing = Arc::new(|| false);

    let error = TextModel::load(&config, [file], &stopped, &Device::flex())
        .expect_err("it was told to stop");

    assert!(matches!(error, Error::Cancelled), "{error}");
}

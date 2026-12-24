//! Filling the models from their checkpoints.
//!
//! A voice comes in two checkpoints: the language model that chooses codec
//! tokens, and the speech tokenizer that turns them into sound. Both name
//! their tensors for the reference implementation's module tree and store
//! every projection transposed, so loading either is a rename and a transpose
//! away from burn's tree. Both are declared rather than performed: the renames
//! are the tables below, the transpose is `PyTorchToBurnAdapter`.

use std::collections::HashSet;
use std::sync::Arc;

use burn::prelude::*;
use burn::store::burn_pack::Tensor as PackTensor;
use burn::store::{
    ChainAdapter, FloatCastAdapter, KeyRemapper, ModuleAdapter, ModuleContext, ModuleSnapshot,
    PyTorchToBurnAdapter,
};
use burn::tensor::DType;

mod lazy;
mod renames;

pub(super) use lazy::lazy_tensors;
use lazy::lazy_tensors_while;

/// Asked as each tensor of a checkpoint is read, the read stopping once it
/// answers false. Owned, because burn reads a tensor whenever it reaches it.
pub type KeepGoing = Arc<dyn Fn() -> bool + Send + Sync>;

/// A read nothing stops.
#[must_use]
pub fn unstopped() -> KeepGoing {
    Arc::new(|| true)
}

use crate::tts::code_predictor::CodePredictor;
use crate::tts::config::{ModelConfig, SpeechTokenizerConfig};
use crate::tts::error::Error;
use crate::tts::speech_tokenizer::SpeechTokenizer;
use crate::tts::talker::Talker;
use crate::tts::translator::{TextModel, TranslatorConfig};
use renames::{
    BLOCK_RENAMES, RENAMES, TEXT_EMBEDDING, TIED_HEAD, TOKENIZER_RENAMES, TOKENIZER_UNREAD,
    TRANSLATOR_RENAMES,
};

/// The one parameter kept in half precision, named by where it loads: the
/// talker's text vocabulary, 151,936 rows of it.
///
/// It is a quarter of the checkpoint and the only parameter that is never
/// multiplied — [`Talker::embed_text`] gathers a few hundred of its rows per
/// batch and widens those. Kept narrow it is 622MB on the device rather than
/// 1.24GB, and the host never builds the wide copy that was its peak while
/// loading.
const GATHERED_ROWS: &str = "weight";

/// Half precision the device can compute in. WGSL has no `bf16`, which is
/// what the checkpoint stores, so a parameter staying narrow still converts.
const NARROW: DType = DType::F16;

/// Whether the one parameter this module keeps in half precision may stay
/// there.
///
/// It is the device's answer rather than the model's: WGSL has a half type
/// only where the adapter offers `shader-f16`, and not every adapter does.
/// Widening doubles the table, and on an 8GB card the voice held 1.15GiB
/// more while it spoke, its peak unchanged; it is what makes the weights
/// runnable at all where the type is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Narrowing {
    /// The device computes in half precision, so the talker's text
    /// vocabulary stays narrow.
    Kept,
    /// It does not, so every parameter loads single-precision.
    Widened,
}

impl Narrowing {
    /// What `device` says: [`Narrowing::Kept`] where it computes in half
    /// precision, [`Narrowing::Widened`] where it does not, which is logged
    /// since the voice then holds more of the device.
    #[must_use]
    pub fn for_device(device: &Device) -> Self {
        if device.supports_dtype(NARROW) {
            return Self::Kept;
        }
        tracing::info!(
            "the device has no half precision, so the voice's text vocabulary \
             loads single-precision and it holds about 1.15GiB more as it speaks"
        );
        Self::Widened
    }
}

/// Casts every floating-point weight to single precision, as burn's
/// [`FloatCastAdapter`] does, but for the talker's text vocabulary where
/// [`Narrowing::Kept`] says it may stay narrow.
///
/// A loaded parameter keeps whatever type its snapshot had, so the `bf16`
/// these checkpoints store would arrive as `bf16`; casting here is what gives
/// every backend one arithmetic, WGSL having no `bf16` at all.
#[derive(Debug, Clone, Copy)]
struct WidenToSinglePrecision(Narrowing);

impl ModuleAdapter for WidenToSinglePrecision {
    fn adapt(&self, tensor: PackTensor, context: ModuleContext<'_>) -> PackTensor {
        // Against the table's own destination: a path spelled out again
        // could match nothing, and widen what this keeps narrow, in silence.
        let gathered = tensor
            .name
            .strip_prefix(TEXT_EMBEDDING)
            .is_some_and(|field| field == GATHERED_ROWS);
        let loaded = match (gathered, self.0) {
            (true, Narrowing::Kept) => NARROW,
            _ => DType::F32,
        };
        FloatCastAdapter::to(loaded).adapt(tensor, context)
    }

    fn clone_box(&self) -> Box<dyn ModuleAdapter> {
        Box::new(*self)
    }
}

/// The talker and the code predictor, which one checkpoint holds together.
#[derive(Module, Debug)]
pub struct Qwen3Tts {
    /// Predicts the first codec group of every frame from the text.
    pub talker: Talker,
    /// Completes each frame's remaining groups.
    pub code_predictor: CodePredictor,
}

impl ModelConfig {
    /// Builds the model with uninitialised weights, for [`Qwen3Tts::load`] to
    /// fill.
    ///
    /// # Panics
    ///
    /// Panics if the code predictor's stream is not the talker's width. The
    /// checkpoints that differ carry a projection between the two, which this
    /// does not implement.
    #[must_use]
    pub fn init(&self, device: &Device) -> Qwen3Tts {
        assert_eq!(
            self.talker.code_predictor.hidden_size, self.talker.hidden_size,
            "the code predictor's {}-wide stream needs a projection from the talker's {}-wide one",
            self.talker.code_predictor.hidden_size, self.talker.hidden_size
        );

        Qwen3Tts {
            talker: self.talker.init(device),
            code_predictor: self.talker.code_predictor.init(device),
        }
    }
}

impl Qwen3Tts {
    /// Reads a `model.safetensors` into a model shaped by `config`.
    ///
    /// The checkpoint's half-precision weights widen to `f32`, which is what
    /// lets one definition serve a device whose shaders have no half type at
    /// all; `narrowing` is whether the one parameter that may stay narrow
    /// does, which is the device's to say.
    ///
    /// # Errors
    ///
    /// The bytes are not a readable safetensors file, the tensors it holds
    /// are not the ones `config` describes — a checkpoint and a configuration
    /// that came from different models, in either direction — or
    /// `keep_going` said to stop.
    pub fn load(
        config: &ModelConfig,
        weights: Vec<u8>,
        narrowing: Narrowing,
        keep_going: &KeepGoing,
        device: &Device,
    ) -> Result<Self, Error> {
        let mut model = config.init(device);
        fill(
            &mut model,
            [weights],
            (&[RENAMES, BLOCK_RENAMES], &[]),
            narrowing,
            keep_going,
        )?;

        Ok(model)
    }
}

impl TextModel {
    /// Reads a Qwen3 text checkpoint into a model shaped by `config`.
    ///
    /// `weights` is the checkpoint's shards, in any order, and is walked
    /// lazily: the 1.7B checkpoint is two files of 3.4GB and 0.6GB, so a
    /// caller reading them as this asks holds one at a time. A parameter is
    /// missing only if no shard supplied it, and a tensor unplaced only if
    /// no shard's model had a home for it.
    ///
    /// # Errors
    ///
    /// The bytes are not a readable safetensors file, the tensors they hold
    /// are not the ones `config` describes — a checkpoint and a
    /// configuration that came from different models, in either direction —
    /// or `keep_going` said to stop.
    pub fn load(
        config: &TranslatorConfig,
        weights: impl IntoIterator<Item = Vec<u8>>,
        keep_going: &KeepGoing,
        device: &Device,
    ) -> Result<Self, Error> {
        let mut model = config.init(device);
        let unread: &[&str] = if config.tie_word_embeddings {
            &[TIED_HEAD]
        } else {
            &[]
        };
        fill(
            &mut model,
            weights,
            (&[TRANSLATOR_RENAMES, BLOCK_RENAMES], unread),
            Narrowing::Widened,
            keep_going,
        )?;

        Ok(model)
    }
}

impl SpeechTokenizer {
    /// Reads a speech tokenizer's `model.safetensors` into a decoder shaped by
    /// `config`.
    ///
    /// # Errors
    ///
    /// The bytes are not a readable safetensors file, the tensors it holds
    /// are not the ones `config` describes — a checkpoint and a configuration
    /// that came from different models, in either direction — or
    /// `keep_going` said to stop.
    pub fn load(
        config: &SpeechTokenizerConfig,
        weights: Vec<u8>,
        keep_going: &KeepGoing,
        device: &Device,
    ) -> Result<Self, Error> {
        let mut model = config.init(device);
        fill(
            &mut model,
            [weights],
            (&[TOKENIZER_RENAMES, BLOCK_RENAMES], TOKENIZER_UNREAD),
            Narrowing::Widened,
            keep_going,
        )?;

        Ok(model)
    }
}

/// Fills `model` from every shard of a checkpoint, holding the two to each
/// other strictly: every parameter must be filled by some shard, and every
/// tensor placed unless its name begins with one of `unread`.
///
/// `unread` names a path as `renames` leaves it, not as the checkpoint spells
/// it, since that is what a tensor with nowhere to go is reported under; the
/// two arrive as one, being always given together. `narrowing` reaches the
/// adapter, and a model with no parameter that may stay narrow passes
/// [`Narrowing::Widened`] because everything in it widens. A read
/// `keep_going` stopped is [`Error::Cancelled`], whatever else the tensors
/// it refused reported.
///
/// A parameter no shard held is missing, so the accounting waits for the last
/// of them; a parameter one shard filled is left alone by the rest, which is
/// what lets a checkpoint arrive in pieces.
fn fill<M: ModuleSnapshot>(
    model: &mut M,
    shards: impl IntoIterator<Item = Vec<u8>>,
    (renames, unread): (&[&[(&str, &str)]], &[&str]),
    narrowing: Narrowing,
    keep_going: &KeepGoing,
) -> Result<(), Error> {
    let remapper = remapper(renames);
    let mut filled: HashSet<String> = HashSet::new();
    let mut unused: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();

    for weights in shards {
        let tensors = lazy_tensors_while(weights, keep_going)?;
        let (tensors, _) = remapper.remap(tensors.into_values().collect());
        let applied = model.apply(
            tensors,
            None,
            Some(Box::new(ChainAdapter::new(
                PyTorchToBurnAdapter,
                WidenToSinglePrecision(narrowing),
            ))),
            false,
        );

        if !keep_going() {
            return Err(Error::Cancelled);
        }
        if !applied.errors.is_empty() {
            return Err(Error::Weights(
                applied
                    .errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; "),
            ));
        }

        filled.extend(applied.applied);
        unused.extend(
            applied
                .unused
                .into_iter()
                .filter(|name| !unread.iter().any(|prefix| name.starts_with(prefix))),
        );
        // Every shard reports every parameter it did not itself supply, so
        // the last one's report already covers the whole model; what an
        // earlier shard filled is struck from it below.
        missing = applied.missing.into_iter().map(|(path, _)| path).collect();
    }

    missing.retain(|path| !filled.contains(path));
    if !missing.is_empty() || !unused.is_empty() {
        return Err(Error::Mismatch { missing, unused });
    }

    Ok(())
}

/// One remapper for every table in `renames`, applied in order.
fn remapper(renames: &[&[(&str, &str)]]) -> KeyRemapper {
    renames
        .iter()
        .copied()
        .flatten()
        .fold(KeyRemapper::new(), |remapper, (from, to)| {
            remapper
                .add_pattern(*from, *to)
                .expect("the rename tables are this module's own")
        })
}

#[cfg(test)]
mod tests;

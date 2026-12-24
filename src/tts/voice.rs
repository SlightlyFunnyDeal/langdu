//! One sentence in, the sound of it out.
//!
//! The two models take turns. The talker reads the prompt, then chooses the
//! first codec group of a frame; the code predictor completes that frame's
//! remaining groups and sums them into the embedding the talker reads next.
//! That repeats until the talker says the utterance is over, and the frames
//! it chose are decoded into samples.
//!
//! Everything the loop computes stays on the device but one number: whether
//! the talker has just ended the utterance, which decides whether to run
//! another step, is read back once a frame.

mod rows;

use burn::prelude::*;

use crate::tts::config::{ModelConfig, SpeechTokenizerConfig};
use crate::tts::decoder::StackState;
use crate::tts::error::Error;
#[cfg(test)]
use crate::tts::load::Narrowing;
use crate::tts::load::Qwen3Tts;
use crate::tts::prompt::{Prompt, PromptBatch, channel};
use crate::tts::sampling::{Sampling, penalise, read_back, record, suppression};
use crate::tts::speech_tokenizer::SpeechTokenizer;
use crate::tts::tokenizer::TextTokenizer;
use rows::{Asked, Outstanding, frames_for, stop};

/// The bytes a voice is made of: two checkpoints and the tokenizer they were
/// trained with.
///
/// Finding them is the frontend's work; this module opens no file.
#[cfg(test)]
pub struct VoiceFiles<'a> {
    /// The language model's `config.json`.
    pub model_config: &'a [u8],
    /// The language model's `model.safetensors`.
    pub model_weights: Vec<u8>,
    /// The speech tokenizer's `config.json`.
    pub speech_config: &'a [u8],
    /// The speech tokenizer's `model.safetensors`.
    pub speech_weights: Vec<u8>,
    /// The `tokenizer.json` the language model was trained with.
    pub tokenizer: &'a [u8],
    /// Whether the device this loads onto computes in half precision.
    pub narrowing: Narrowing,
}

/// The pieces a voice is assembled from, both models already on the device
/// beside the configurations they were built from.
#[derive(Debug)]
pub struct VoiceParts {
    /// The language model's configuration.
    pub config: ModelConfig,
    /// The talker and the code predictor.
    pub model: Qwen3Tts,
    /// The speech tokenizer's configuration.
    pub speech_config: SpeechTokenizerConfig,
    /// The speech tokenizer's decoder.
    pub speech: SpeechTokenizer,
}

/// What to say, and how.
#[derive(Debug, Clone, Default)]
pub struct SpeechOptions {
    /// The checkpoint's name for the voice to speak in.
    pub speaker: Option<String>,
    /// The checkpoint's name for the language to read as. Without one the
    /// preamble says so and the checkpoint decides for itself.
    pub language: Option<String>,
    /// How every token is chosen.
    pub sampling: Sampling,
}

impl SpeechOptions {
    /// The most frames `sentence` may run to before it is cut off, whatever is
    /// spoken beside it.
    #[must_use]
    pub fn cap(&self, sentence: &str) -> usize {
        frames_for(sentence).min(self.sampling.max_frames)
    }
}

/// A voice: both models, the tokenizer, and what the checkpoints say they are.
#[derive(Debug)]
pub struct Voice {
    model: Qwen3Tts,
    speech: SpeechTokenizer,
    tokenizer: TextTokenizer,
    config: ModelConfig,
    device: Device,
    sample_rate: u32,
}

impl Voice {
    /// Reads both checkpoints and the tokenizer into a voice.
    ///
    /// # Errors
    ///
    /// Either configuration is unparseable or contradicts itself, either set
    /// of weights does not match the model its configuration describes, or
    /// the tokenizer is not the one the language model was trained with.
    #[cfg(test)]
    pub fn load(files: VoiceFiles<'_>, device: &Device) -> Result<Self, Error> {
        let config = ModelConfig::from_json_bytes(files.model_config)?;
        let speech_config = SpeechTokenizerConfig::from_json_bytes(files.speech_config)?;
        let unstopped = crate::tts::unstopped();
        let weights = files.model_weights;
        let model = Qwen3Tts::load(&config, weights, files.narrowing, &unstopped, device)?;
        let speech =
            SpeechTokenizer::load(&speech_config, files.speech_weights, &unstopped, device)?;

        Self::assemble(
            VoiceParts {
                config,
                model,
                speech_config,
                speech,
            },
            files.tokenizer,
            device,
        )
    }

    /// Joins models that are already loaded into a voice.
    ///
    /// Both checkpoints are gigabytes, and loading a voice from the bytes of
    /// both at once has a caller that reads them itself holding the second
    /// while the first is being read. This is the seam that lets it
    /// read, load, and let go of one before it reaches for the other. When
    /// the bytes come from is the caller's to decide; this module opens no
    /// file and so cannot decide it here.
    ///
    /// # Errors
    ///
    /// The tokenizer is not the one the language model was trained with.
    pub fn assemble(parts: VoiceParts, tokenizer: &[u8], device: &Device) -> Result<Self, Error> {
        Ok(Self {
            model: parts.model,
            speech: parts.speech,
            tokenizer: TextTokenizer::from_json_bytes(tokenizer)?,
            config: parts.config,
            device: device.clone(),
            sample_rate: parts.speech_config.output_sample_rate,
        })
    }

    /// Speaks one sentence, returning its samples.
    ///
    /// The samples stay on the device, and reading them back is the caller's.
    ///
    /// A seed in `options` reseeds the device's generator, which every model
    /// on that device shares.
    ///
    /// # Errors
    ///
    /// The checkpoint has no such voice or language, the sentence does not
    /// encode, the device fails, or the talker ends the utterance before
    /// speaking any of it.
    #[cfg(test)]
    pub fn say(&self, text: &str, options: &SpeechOptions) -> Result<Tensor<1>, Error> {
        Ok(self.speech.decode(self.generate(text, options)?))
    }

    /// Speaks several sentences in one pass, handing each to `heard` as it
    /// finishes.
    ///
    /// The models run at the batch's width rather than one sentence at a
    /// time, which is most of what makes this faster than the same sentences
    /// spoken in turn: a step costs a device nearly what one row of it would.
    /// The batch takes as long as its longest sentence, but a sentence
    /// reaches `heard` when its own utterance ends, not when the batch does.
    ///
    /// Each sentence answers for itself: one that ends before speaking is
    /// `Err(Error::Silent)` while its batchmates are unaffected. `heard` is
    /// called at most once per sentence, and the outer result is what says
    /// whether it was called for all of them: an error means every sentence
    /// not already handed over never will be.
    ///
    /// `keep_going` is asked once per frame, and answering `false` abandons
    /// the batch with [`Error::Cancelled`]. A caller that owns the device
    /// needs it to be able to put the device down: a batch runs for tens of
    /// seconds, and there is otherwise no point at which it lets go.
    ///
    /// A seed in `options` reseeds the device's generator, which every model
    /// on that device shares.
    ///
    /// # Errors
    ///
    /// The checkpoint has no such voice or language, a sentence does not
    /// encode, the device fails, the longest sentence leaves no room to
    /// speak, or `keep_going` asked for the batch to stop.
    pub fn say_each(
        &self,
        texts: &[&str],
        options: &SpeechOptions,
        mut heard: impl FnMut(usize, Result<Tensor<1>, Error>),
        keep_going: impl FnMut() -> bool,
    ) -> Result<(), Error> {
        self.generate_each(
            texts,
            options,
            |row, grid| {
                heard(row, grid.map(|grid| self.speech.decode(grid)));
            },
            keep_going,
        )
    }

    /// Chooses the codec tokens for one sentence, shaped
    /// `(codebooks, frames)`, without decoding them.
    ///
    /// A seed in `options` reseeds the device's generator, which every model
    /// on that device shares.
    ///
    /// # Errors
    ///
    /// As [`Self::say`].
    #[cfg(test)]
    pub fn generate(&self, text: &str, options: &SpeechOptions) -> Result<Tensor<2, Int>, Error> {
        let mut spoken = None;
        self.generate_each(&[text], options, |_, grid| spoken = Some(grid), || true)?;

        spoken.unwrap_or(Err(Error::Silent))
    }

    /// The checkpoint's names for the voices it can speak in.
    pub fn speakers(&self) -> impl Iterator<Item = &str> {
        self.config.talker.speaker_ids.keys().map(String::as_str)
    }

    /// Samples per second of the audio this voice produces.
    #[must_use]
    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The token grids of several sentences, each handed over as its
    /// utterance ends.
    fn generate_each(
        &self,
        texts: &[&str],
        options: &SpeechOptions,
        mut ended: impl FnMut(usize, Result<Tensor<2, Int>, Error>),
        keep_going: impl FnMut() -> bool,
    ) -> Result<(), Error> {
        if let Some(seed) = options.sampling.seed {
            self.device.seed(seed);
        }

        let asked = self.lay_out(texts, options)?;

        let outstanding = self.speak(&asked, &options.sampling, &mut ended, keep_going)?;

        for (row, spoken) in outstanding {
            ended(row, spoken);
        }
        Ok(())
    }

    /// Resolves what the caller asked for against what the checkpoint holds,
    /// and lays every sentence out across both channels, each capped by its
    /// own length.
    fn lay_out(&self, texts: &[&str], options: &SpeechOptions) -> Result<Asked, Error> {
        let talker = &self.config.talker;
        let speaker = named(options.speaker.as_deref(), "voice", |name| {
            talker.speaker_id(name)
        })?;
        let language = named(options.language.as_deref(), "language", |name| {
            talker.language_id(name)
        })?;

        let prompts = texts
            .iter()
            .map(|text| {
                let sentence = self.tokenizer.encode_prompt(text)?;
                Ok(Prompt::build(&self.config, &sentence, speaker, language))
            })
            .collect::<Result<Vec<_>, Error>>()?;

        Ok(Asked {
            prompts: PromptBatch::new(&prompts, self.config.tts_pad_token_id),
            caps: texts.iter().map(|text| options.cap(text)).collect(),
        })
    }

    /// Frames there is room to speak after the prompts have been read.
    ///
    /// The cap is the checkpoint's trained context: positions past it are
    /// ones it never learned to attend, so what it can reach bounds the
    /// longest any row may speak. A batch is padded to its longest sentence,
    /// so it is that sentence which decides the room they all share.
    ///
    /// # Errors
    ///
    /// The sentences leave no room to say anything — either because the
    /// longest fills the context on its own, or because the caller asked for
    /// no frames.
    fn budget(&self, asked: &Asked) -> Result<usize, Error> {
        let reach = self.config.talker.max_position_embeddings;
        let wanted = asked.caps.iter().copied().max().unwrap_or_default();

        match asked.prompts.room_within(reach, wanted) {
            0 => Err(Error::Request(format!(
                "there is no room to speak: the sentence takes {} of the {reach} \
                 positions it can address, and {wanted} frames were asked for",
                asked.prompts.len(),
            ))),
            budget => Ok(budget),
        }
    }

    /// Reads the whole batch, leaving every row at the position it speaks
    /// from — which left-padding makes the same column for all of them.
    fn prefill(&self, batch: &PromptBatch, state: &mut StackState) -> Tensor<3> {
        let read = self
            .model
            .talker
            .forward(batch.embed(&self.model.talker, &self.device), state);

        read.narrow(1, batch.len() - 1, 1)
    }

    /// Scores every codec token for every row, forbidding what voices
    /// nothing and discouraging what that row has already said.
    fn score(
        &self,
        hidden: Tensor<3>,
        forbidden: &Tensor<2>,
        spoken: &Tensor<2>,
        penalty: f64,
    ) -> Tensor<2> {
        let rows = hidden.dims()[0];
        let scores = self
            .model
            .talker
            .logits(hidden)
            .reshape([rows, self.config.talker.vocab_size])
            .add(forbidden.clone());

        penalise(scores, spoken, penalty)
    }

    /// The running state of both stacks, each sized to what this batch will
    /// reach: the talker to the prompt and every frame it may yet speak but the
    /// last, which it never reads back, the code predictor to one frame.
    fn states(&self, batch: &PromptBatch, budget: usize) -> (StackState, StackState) {
        let talker = &self.config.talker;
        let predictor = &talker.code_predictor;

        (
            talker
                .stack()
                .state_over(batch.padded(), budget - 1, &self.device),
            predictor
                .stack()
                .state(predictor.num_code_groups, &self.device),
        )
    }

    /// The scores that forbid the talker everything voicing no sound, save
    /// the one token it needs to end an utterance with.
    fn forbidden(&self) -> Tensor<2> {
        let talker = &self.config.talker;

        suppression(
            talker.vocab_size,
            talker.code_predictor.vocab_size,
            talker.codec_eos_token_id,
            &self.device,
        )
    }

    /// The two models taking turns, a frame at a time across the whole
    /// batch, until every row has ended its utterance or reached its cap.
    ///
    /// A row that has ended keeps being stepped — the rows are independent
    /// under the mask, and dropping one would reshape every tensor in the
    /// loop — but nothing it draws is kept.
    ///
    /// A row that ends while others still speak is handed to `ended` there
    /// and then; the rows the loop itself ends with are returned instead,
    /// for the caller to decode once these caches have gone.
    fn speak(
        &self,
        asked: &Asked,
        sampling: &Sampling,
        ended: &mut impl FnMut(usize, Result<Tensor<2, Int>, Error>),
        mut keep_going: impl FnMut() -> bool,
    ) -> Result<Outstanding, Error> {
        let talker = &self.model.talker;
        let ends_utterance = self.config.talker.codec_eos_token_id;
        let batch = &asked.prompts;
        let rows = batch.rows();
        let budget = self.budget(asked)?;
        let (mut state, mut groups) = self.states(batch, budget);

        let mut hidden = self.prefill(batch, &mut state);
        let forbidden = self.forbidden();
        let trailing = talker.embed_text(channel(&[self.config.tts_pad_token_id], &self.device));
        let mut spoken = Tensor::<2>::zeros([rows, self.config.talker.vocab_size], &self.device);
        let mut frames = Vec::with_capacity(budget);
        let mut speaking = vec![true; rows];

        loop {
            if !keep_going() {
                return Err(Error::Cancelled);
            }

            let scored = self.score(
                hidden.clone(),
                &forbidden,
                &spoken,
                sampling.repetition_penalty,
            );
            let chosen = sampling.talker.draw(scored);
            let drawn = read_back(chosen.clone())?;

            let stopped = stop(
                (0..rows)
                    .filter(|&row| drawn[row] == ends_utterance || frames.len() == asked.caps[row]),
                &mut speaking,
                &frames,
            );
            if !speaking.contains(&true) {
                return Ok(stopped);
            }
            for (row, spoken) in stopped {
                ended(row, spoken);
            }

            spoken = record(spoken, chosen.clone());
            let group_zero = talker.embed_codec(chosen.clone());
            let completed =
                self.model
                    .code_predictor
                    .predict(hidden, group_zero, sampling.groups, &mut groups);

            frames.push(Tensor::cat(vec![chosen, completed.tokens], 1).unsqueeze_dim(1));
            // The last frame a batch is allowed is already whole, so reading it
            // back in would be a talker step scored and dropped.
            if frames.len() == budget {
                return Ok(stop(0..rows, &mut speaking, &frames));
            }
            hidden = talker.forward(completed.embedding.add(trailing.clone()), &mut state);
        }
    }
}

/// Resolves a name the caller gave against what the checkpoint holds.
fn named(
    name: Option<&str>,
    kind: &str,
    lookup: impl Fn(&str) -> Option<u32>,
) -> Result<Option<u32>, Error> {
    let Some(name) = name else {
        return Ok(None);
    };
    lookup(name)
        .map(Some)
        .ok_or_else(|| Error::Request(format!("it has no {kind} named {name:?}")))
}

#[cfg(test)]
mod tests;

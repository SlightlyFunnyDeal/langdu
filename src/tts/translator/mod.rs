//! Translation: a Qwen3 text model, and the turns it is asked in.
//!
//! The same decoder the talker is a stack of, reading one channel and
//! answering in text. What it is for here is one sentence of Chinese at a
//! time; what it is is a language model, and nothing below this module knows
//! the difference.

mod config;
mod model;
mod prompt;

use burn::prelude::*;

use crate::tts::padding::Padded;
use crate::tts::prompt::rows;
use crate::tts::sampling::{Filters, read_back};
use crate::tts::tokenizer::TextTokenizer;
use crate::tts::{Error, KeepGoing};

pub use config::TranslatorConfig;
pub use model::TextModel;

/// How a translation is drawn.
#[derive(Debug, Clone, Copy)]
pub struct TranslateOptions {
    /// How each token is chosen. Greedy by default: a translation is wanted
    /// twice the same, and what is kept the first time is what a reader will
    /// see again. Varying it is how a caller asks for a second opinion on a
    /// sentence whose first reading was wrong.
    pub filters: Filters,
    /// Tokens a row may draw before it is cut off. `None` lets the sentence's
    /// own length decide, which is what it usually should.
    pub max_tokens: Option<usize>,
}

impl Default for TranslateOptions {
    fn default() -> Self {
        Self {
            filters: Filters::greedy(),
            max_tokens: None,
        }
    }
}

/// A Qwen3 text model and the tokenizer it reads and answers through.
#[derive(Debug)]
pub struct Translator {
    model: TextModel,
    tokenizer: TextTokenizer,
    config: TranslatorConfig,
    device: Device,
    ends: Vec<u32>,
}

impl Translator {
    /// Reads a Qwen3 text checkpoint, its tokenizer, and the configuration
    /// that shapes it.
    ///
    /// `weights` is the checkpoint's shards, walked lazily, so a caller
    /// reading them as this asks holds one at a time.
    ///
    /// # Errors
    ///
    /// The configuration is unparseable or contradicts itself, the weights
    /// do not match the model it describes, the tokenizer is not one this
    /// checkpoint's template can be spelled with, or `keep_going` said to
    /// stop.
    pub fn load(
        config: &[u8],
        weights: impl IntoIterator<Item = Vec<u8>>,
        tokenizer: &[u8],
        keep_going: &KeepGoing,
        device: &Device,
    ) -> Result<Self, Error> {
        let config = TranslatorConfig::from_json_bytes(config)?;
        let model = TextModel::load(&config, weights, keep_going, device)?;
        let tokenizer = TextTokenizer::from_json_bytes(tokenizer)?;

        for token in prompt::TEMPLATE_TOKENS {
            tokenizer.control(token)?;
        }
        let ends = vec![
            config.eos_token_id,
            tokenizer.control(prompt::ENDS_TURN)?,
            tokenizer.control(prompt::ENDS_TEXT)?,
        ];

        Ok(Self {
            model,
            tokenizer,
            config,
            device: device.clone(),
            ends,
        })
    }

    /// Translates one sentence.
    ///
    /// # Errors
    ///
    /// As [`Self::translate_each`], and the sentence ending before it began.
    #[cfg(test)]
    pub fn translate(&self, sentence: &str, options: &TranslateOptions) -> Result<String, Error> {
        let mut said = None;
        self.translate_each(&[sentence], options, |_, answer| {
            said = Some(answer);
        })?;

        said.unwrap_or(Err(Error::Silent))
    }

    /// Translates several sentences as one batch, each handed over as its own
    /// turn ends.
    ///
    /// The model runs at the batch's width rather than a sentence at a time,
    /// which is most of what makes this faster than the same sentences asked
    /// for in turn: a step costs a device nearly what one row of it would.
    /// The batch takes as long as its longest translation, but a sentence
    /// reaches `answered` when its own turn ends, not when the batch does.
    ///
    /// A row that draws nothing at all is `Err(Error::Silent)` while its
    /// batchmates are unaffected; a row that fills its allowance keeps what
    /// it drew, a translation cut short being worth more than none.
    ///
    /// # Errors
    ///
    /// A sentence does not encode, the device fails, or the longest prompt
    /// leaves no room to answer.
    #[cfg(test)]
    pub fn translate_each(
        &self,
        sentences: &[&str],
        options: &TranslateOptions,
        answered: impl FnMut(usize, Result<String, Error>),
    ) -> Result<(), Error> {
        self.translate_while(sentences, options, answered, || true)
    }

    /// The same, asking `keep_going` once a token and abandoning the batch
    /// with [`Error::Cancelled`] where it answers `false`.
    ///
    /// A caller that owns the device needs this to be able to put the device
    /// down: a batch runs for tens of seconds, and there is otherwise no
    /// point at which it lets go.
    ///
    /// # Errors
    ///
    /// A sentence does not encode, the device fails, the longest prompt
    /// leaves no room to answer, or `keep_going` asks it to stop.
    pub fn translate_while(
        &self,
        sentences: &[&str],
        options: &TranslateOptions,
        mut answered: impl FnMut(usize, Result<String, Error>),
        mut keep_going: impl FnMut() -> bool,
    ) -> Result<(), Error> {
        if sentences.is_empty() {
            return Ok(());
        }

        let prompts = sentences
            .iter()
            .map(|sentence| prompt::encoded(&self.tokenizer, sentence))
            .collect::<Result<Vec<_>, Error>>()?;
        let padded = Padded::over(prompts.iter().map(Vec::len));
        let budget = self.budget(&padded, sentences, options)?;
        let mut state = self
            .config
            .stack()
            .state_over(&padded, budget, &self.device);
        let mut answering = answering_over(padded.rows());

        let mut read = self.laid(&padded, &prompts);
        for drawn in 0..budget {
            if !keep_going() {
                return Err(Error::Cancelled);
            }

            let scores = self.model.forward(read, &mut state);
            let chosen = options.filters.draw(scores);
            let tokens = read_back(chosen.clone())?;
            self.settle(&tokens, &mut answering, &mut answered);
            if answering.iter().all(Option::is_none) {
                return Ok(());
            }
            // The last token a row is allowed is one it has already drawn, so
            // reading it back in would be a whole step scored and dropped.
            if drawn + 1 == budget {
                break;
            }

            read = chosen;
        }

        self.give_up(&mut answering, &mut answered);
        Ok(())
    }

    /// Records what each row drew, handing over the rows whose turn the token
    /// they drew has just ended.
    fn settle(
        &self,
        tokens: &[u32],
        answering: &mut Answering,
        answered: &mut impl FnMut(usize, Result<String, Error>),
    ) {
        for (row, token) in tokens.iter().enumerate() {
            let Some(drawn) = answering[row].as_mut() else {
                continue;
            };
            if self.ends.contains(token) {
                self.hand_over(row, answering, answered);
            } else {
                drawn.push(*token);
            }
        }
    }

    /// Hands over every row that never ended its own turn, with what it drew
    /// before the allowance ran out.
    fn give_up(
        &self,
        answering: &mut Answering,
        answered: &mut impl FnMut(usize, Result<String, Error>),
    ) {
        for row in 0..answering.len() {
            if answering[row].is_some() {
                self.hand_over(row, answering, answered);
            }
        }
    }

    /// Closes one row and answers for it. Taking what it drew is what makes
    /// a row answered at most once: there is nothing left to answer with.
    fn hand_over(
        &self,
        row: usize,
        answering: &mut Answering,
        answered: &mut impl FnMut(usize, Result<String, Error>),
    ) {
        if let Some(drawn) = answering[row].take() {
            answered(row, self.said(&drawn));
        }
    }

    /// What a row drew, read back as the text it spells.
    fn said(&self, drawn: &[u32]) -> Result<String, Error> {
        if drawn.is_empty() {
            Err(Error::Silent)
        } else {
            self.tokenizer
                .decode(drawn)
                .map(|said| said.trim().to_owned())
        }
    }

    /// Every prompt as one padded rectangle of token positions.
    fn laid(&self, padded: &Padded, prompts: &[Vec<u32>]) -> Tensor<2, Int> {
        let filler = self.config.eos_token_id;
        let tokens: Vec<u32> = (0..padded.rows())
            .flat_map(|row| padded.row(row, &prompts[row], filler))
            .collect();

        rows(&tokens, [padded.rows(), padded.width()], &self.device)
    }

    /// Tokens there is room to draw once the prompts have been read.
    ///
    /// The cap is the checkpoint's trained context: positions past it are
    /// ones it never learned to attend, so what it can reach bounds what the
    /// caller may ask for.
    fn budget(
        &self,
        padded: &Padded,
        sentences: &[&str],
        options: &TranslateOptions,
    ) -> Result<usize, Error> {
        let reach = self.config.max_position_embeddings;
        let wanted = options
            .max_tokens
            .unwrap_or_else(|| prompt::allowance(sentences));

        match padded.room_within(reach, wanted) {
            0 => Err(Error::Request(format!(
                "there is no room to answer: the prompt takes {} of the {reach} \
                 positions this checkpoint can address, and {wanted} tokens were asked for",
                padded.width(),
            ))),
            budget => Ok(budget),
        }
    }
}

/// What each row of a batch has drawn, for as long as its turn is open.
///
/// `None` is a row already answered for, which is why it is one vector rather
/// than a flag beside the tokens: a row cannot be open and have nothing to
/// answer with, nor be answered twice. A row that has ended keeps being
/// stepped — the rows are independent under the mask, and dropping one would
/// reshape every tensor in the loop — but nothing it draws thereafter is kept.
type Answering = Vec<Option<Vec<u32>>>;

/// A batch with every row's turn still open.
fn answering_over(rows: usize) -> Answering {
    vec![Some(Vec::new()); rows]
}

#[cfg(test)]
mod tests;

//! The positions the talker reads before it says anything.
//!
//! Both of the talker's channels run the whole length of the prompt. The text
//! channel carries the sentence; the codec channel carries a preamble naming
//! the language and the voice, then filler while the sentence is read, and
//! ends on the token that starts generation. Where one channel has nothing to
//! say it holds its own filler token, except across the template's opening,
//! where the codec channel is silent rather than filled.

use burn::prelude::*;

use crate::tts::config::ModelConfig;
use crate::tts::padding::Padded;
use crate::tts::talker::Talker;
use crate::tts::tokenizer::PromptTokens;

/// What the codec channel holds where it is silent.
///
/// The mask keeps these positions out of the stream, so the value is never
/// read and any would do. It is zero because that is what the implementation
/// this was ported from records, and a fixture comparing the two channels
/// position by position should not need an exception for three of them.
const UNVOICED: u32 = 0;

/// Every position of both channels, and where the codec channel is silent.
///
/// The three run in parallel and are the same length; [`Self::build`] is what
/// keeps them so.
#[derive(Debug, Clone)]
pub struct Prompt {
    /// The text channel.
    pub text: Vec<u32>,
    /// The codec channel.
    pub codec: Vec<u32>,
    /// Whether each position's codec token is summed into the stream.
    pub carries_codec: Vec<bool>,
}

impl Prompt {
    /// Lays out the prompt for one sentence.
    ///
    /// `speaker` and `language` are codec tokens, resolved against the
    /// checkpoint by [`crate::tts::config::TalkerConfig::speaker_id`] and
    /// [`crate::tts::config::TalkerConfig::language_id`]. Without a language the preamble
    /// says so, and the checkpoint decides for itself.
    #[must_use]
    pub fn build(
        config: &ModelConfig,
        sentence: &PromptTokens,
        speaker: Option<u32>,
        language: Option<u32>,
    ) -> Self {
        let talker = &config.talker;
        let mut prompt = Self {
            text: Vec::new(),
            codec: Vec::new(),
            carries_codec: Vec::new(),
        };

        for &token in &sentence.role {
            prompt.push(token, UNVOICED, false);
        }

        let preamble = match language {
            Some(language) => vec![
                talker.codec_think_id,
                talker.codec_think_bos_id,
                language,
                talker.codec_think_eos_id,
            ],
            None => vec![
                talker.codec_nothink_id,
                talker.codec_think_bos_id,
                talker.codec_think_eos_id,
            ],
        };
        for token in preamble {
            prompt.push(config.tts_pad_token_id, token, true);
        }

        if let Some(speaker) = speaker {
            prompt.push(config.tts_pad_token_id, speaker, true);
        }

        prompt.push(config.tts_bos_token_id, talker.codec_pad_id, true);
        for &token in &sentence.content {
            prompt.push(token, talker.codec_pad_id, true);
        }
        prompt.push(config.tts_eos_token_id, talker.codec_pad_id, true);
        prompt.push(config.tts_pad_token_id, talker.codec_bos_id, true);

        prompt
    }

    /// Positions the talker prefills.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.text.len()
    }

    /// Sums both channels into the one stream the stack reads.
    #[must_use]
    #[cfg(test)]
    pub fn embed(&self, talker: &Talker, device: &Device) -> Tensor<3> {
        PromptBatch::single(self).embed(talker, device)
    }

    fn push(&mut self, text: u32, codec: u32, carries_codec: bool) {
        self.text.push(text);
        self.codec.push(codec);
        self.carries_codec.push(carries_codec);
    }
}

/// Several prompts laid out as one, padded on the left to a common length.
///
/// Padded on the left, so that whatever a prompt's length its last real
/// position is the column generation continues from. A padding position
/// carries the filler both channels use where they have nothing to say.
#[derive(Debug, Clone)]
pub struct PromptBatch {
    text: Vec<u32>,
    codec: Vec<u32>,
    carries_codec: Vec<bool>,
    padded: Padded,
}

impl PromptBatch {
    /// Pads every prompt on the left to the length of the longest.
    ///
    /// `padding_text` is what a padded position holds on the text channel;
    /// its codec channel is silent, as the template's opening is.
    #[must_use]
    pub fn new(prompts: &[Prompt], padding_text: u32) -> Self {
        let padded = Padded::over(prompts.iter().map(Prompt::len));
        let cells = padded.rows() * padded.width();
        let mut text = Vec::with_capacity(cells);
        let mut codec = Vec::with_capacity(cells);
        let mut carries_codec = Vec::with_capacity(cells);

        for (row, prompt) in prompts.iter().enumerate() {
            text.extend(padded.row(row, &prompt.text, padding_text));
            codec.extend(padded.row(row, &prompt.codec, UNVOICED));
            carries_codec.extend(padded.row(row, &prompt.carries_codec, false));
        }

        Self {
            text,
            codec,
            carries_codec,
            padded,
        }
    }

    /// One prompt as a batch of one, which has nothing to pad to — so the
    /// filler is the one both channels already hold where they are silent.
    #[must_use]
    #[cfg(test)]
    pub fn single(prompt: &Prompt) -> Self {
        Self::new(std::slice::from_ref(prompt), UNVOICED)
    }

    /// Positions each row of the batch prefills, padding included.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.padded.width()
    }

    /// Whether the batch has no positions at all.
    #[must_use]
    #[cfg(test)]
    pub const fn is_empty(&self) -> bool {
        self.padded.is_empty()
    }

    /// Prompts in the batch.
    #[must_use]
    pub const fn rows(&self) -> usize {
        self.padded.rows()
    }

    /// How many leading positions of each row are padding.
    #[must_use]
    #[cfg(test)]
    pub fn padding(&self) -> &[usize] {
        self.padded.padding()
    }

    /// How this batch is laid out, for a stack that has to be masked the same
    /// way it was padded.
    #[must_use]
    pub(crate) const fn padded(&self) -> &Padded {
        &self.padded
    }

    /// Positions left inside `reach` once this batch has been read, capped at
    /// `wanted`.
    #[must_use]
    pub const fn room_within(&self, reach: usize, wanted: usize) -> usize {
        self.padded.room_within(reach, wanted)
    }

    /// Sums both channels of every row into the one stream the stack reads.
    #[must_use]
    pub fn embed(&self, talker: &Talker, device: &Device) -> Tensor<3> {
        let shape = [self.rows(), self.len()];
        let carried: Vec<f32> = self
            .carries_codec
            .iter()
            .map(|carries| f32::from(u8::from(*carries)))
            .collect();
        let mask =
            Tensor::<1>::from_floats(carried.as_slice(), device).reshape([shape[0], shape[1], 1]);

        let text = talker.embed_text(rows(&self.text, shape, device));
        let codec = talker.embed_codec(rows(&self.codec, shape, device));

        text.add(codec.mul(mask))
    }
}

/// One channel as the token tensor an embedding indexes with.
pub(crate) fn channel(tokens: &[u32], device: &Device) -> Tensor<2, Int> {
    rows(tokens, [1, tokens.len()], device)
}

/// Tokens laid out row-major as the token tensor an embedding indexes with.
pub(crate) fn rows(tokens: &[u32], shape: [usize; 2], device: &Device) -> Tensor<2, Int> {
    let tokens: Vec<i32> = tokens.iter().map(|&token| token as i32).collect();
    Tensor::<1, Int>::from_ints(tokens.as_slice(), device).reshape(shape)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::config::TalkerConfig;
    use crate::tts::fixture::shrink_talker;
    use crate::tts::test_support::assert_close;

    const CONFIG_0B6: &[u8] = include_bytes!("../../tests/fixtures/config-0b6.json");

    fn config() -> ModelConfig {
        ModelConfig::from_json_bytes(CONFIG_0B6).expect("valid config")
    }

    /// A sentence already through the template: three framing tokens and two
    /// of content.
    fn sentence() -> PromptTokens {
        PromptTokens {
            role: vec![10, 11, 12],
            content: vec![20, 21],
        }
    }

    #[test]
    fn the_template_opens_the_prompt_with_the_codec_channel_silent() {
        let config = config();
        let prompt = Prompt::build(&config, &sentence(), None, None);

        assert_eq!(prompt.text[..3], [10, 11, 12]);
        assert_eq!(prompt.carries_codec[..3], [false; 3]);
        assert!(prompt.carries_codec[3..].iter().all(|carries| *carries));
    }

    #[test]
    fn a_language_names_itself_in_the_preamble() {
        let config = config();
        let language = config.talker.language_id("chinese").expect("a language");
        let talker = &config.talker;

        let prompt = Prompt::build(&config, &sentence(), None, Some(language));

        assert_eq!(
            prompt.codec[3..7],
            [
                talker.codec_think_id,
                talker.codec_think_bos_id,
                language,
                talker.codec_think_eos_id
            ]
        );
        assert_eq!(prompt.text[3..7], [config.tts_pad_token_id; 4]);
    }

    /// Without a language the preamble is a position shorter, and says so with
    /// its own token rather than leaving the language one out.
    #[test]
    fn no_language_says_so_rather_than_going_quiet() {
        let config = config();
        let talker = &config.talker;

        let named = Prompt::build(&config, &sentence(), None, Some(2055));
        let unnamed = Prompt::build(&config, &sentence(), None, None);

        assert_eq!(unnamed.codec[3], talker.codec_nothink_id);
        assert_eq!(unnamed.len() + 1, named.len());
    }

    #[test]
    fn a_speaker_takes_the_position_after_the_preamble() {
        let config = config();
        let speaker = config.talker.speaker_id("vivian").expect("a speaker");

        let voiced = Prompt::build(&config, &sentence(), Some(speaker), None);
        let unvoiced = Prompt::build(&config, &sentence(), None, None);

        assert_eq!(voiced.codec[6], speaker);
        assert_eq!(voiced.text[6], config.tts_pad_token_id);
        assert_eq!(voiced.len(), unvoiced.len() + 1);
    }

    /// The sentence is read on the text channel between the token that opens
    /// it and the one that closes it, and generation starts on the position
    /// after.
    #[test]
    fn the_sentence_is_framed_and_generation_opens_the_last_position() {
        let config = config();
        let talker = &config.talker;

        let prompt = Prompt::build(&config, &sentence(), None, None);

        assert_eq!(
            prompt.text[6..11],
            [
                config.tts_bos_token_id,
                20,
                21,
                config.tts_eos_token_id,
                config.tts_pad_token_id,
            ]
        );
        assert_eq!(prompt.codec[6..10], [talker.codec_pad_id; 4]);
        assert_eq!(prompt.codec[10], talker.codec_bos_id);
        assert_eq!(prompt.len(), 11);
    }

    /// A batch pads on the left, so that whatever a row's length, its last
    /// real position is the column generation continues from.
    #[test]
    fn a_batch_pads_the_shorter_prompts_on_the_left() {
        let config = config();
        let short = Prompt::build(&config, &sentence(), None, None);
        let longer = PromptTokens {
            role: vec![10, 11, 12],
            content: vec![20, 21, 22, 23],
        };
        let longer = Prompt::build(&config, &longer, None, None);

        let batch = PromptBatch::new(&[short.clone(), longer.clone()], config.tts_pad_token_id);

        let padding = longer.len() - short.len();
        assert_eq!(batch.len(), longer.len());
        assert_eq!(batch.rows(), 2);
        assert_eq!(batch.padding(), [padding, 0]);
        assert_eq!(
            batch.text[batch.len() - 1],
            *short.text.last().expect("a last position")
        );
        assert_eq!(
            batch.text[2 * batch.len() - 1],
            *longer.text.last().expect("a last position")
        );
        assert_eq!(
            batch.text[..padding],
            vec![config.tts_pad_token_id; padding]
        );
        assert_eq!(batch.carries_codec[..padding], vec![false; padding]);
    }

    /// One prompt is a batch of one with nothing padded, which is what lets
    /// the single-sentence path be the batched one.
    #[test]
    fn one_prompt_is_a_batch_of_one() {
        let config = config();
        let prompt = Prompt::build(&config, &sentence(), None, None);

        let batch = PromptBatch::single(&prompt);

        assert_eq!(batch.rows(), 1);
        assert_eq!(batch.len(), prompt.len());
        assert_eq!(batch.padding(), [0]);
        assert!(!batch.is_empty());
    }

    #[test]
    fn a_batch_embeds_one_stream_for_every_row() {
        let device = Device::flex();
        let mut config = config();
        config.talker = small();
        let talker = config.talker.init(&device);
        let prompt = Prompt::build(&config, &sentence(), None, None);
        let batch = PromptBatch::new(&[prompt.clone(), prompt.clone()], config.tts_pad_token_id);

        let embedded = batch.embed(&talker, &device);

        assert_eq!(
            embedded.dims(),
            [2, prompt.len(), config.talker.hidden_size]
        );
        assert_close(
            embedded.narrow(0, 1, 1),
            prompt.embed(&talker, &device),
            1e-6,
        );
    }

    /// A shrunk talker, keeping both vocabularies whole so that the real
    /// control tokens still index into them.
    fn small() -> TalkerConfig {
        let mut config = config().talker;
        shrink_talker(&mut config);
        config
    }

    /// Where the codec channel is silent the position is its text embedding
    /// alone, and where it is not the two are summed.
    #[test]
    fn silence_on_the_codec_channel_contributes_nothing() {
        let device = Device::flex();
        let mut config = config();
        config.talker = small();
        let talker = config.talker.init(&device);
        let prompt = Prompt::build(&config, &sentence(), None, None);

        let embedded = prompt.embed(&talker, &device);
        let text = talker.embed_text(channel(&prompt.text, &device));
        let codec = talker.embed_codec(channel(&prompt.codec, &device));

        assert_eq!(
            embedded.dims(),
            [1, prompt.len(), config.talker.hidden_size]
        );
        assert_close(
            embedded.clone().narrow(1, 0, 3),
            text.clone().narrow(1, 0, 3),
            1e-6,
        );
        assert_close(
            embedded.narrow(1, 3, 1),
            text.narrow(1, 3, 1).add(codec.narrow(1, 3, 1)),
            1e-6,
        );
    }
}

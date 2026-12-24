//! The architecture configuration a checkpoint's `config.json` states.
//!
//! Nothing here is defaulted. The 0.6B and 1.7B checkpoints differ in
//! `hidden_size` and `text_hidden_size`, so a defaulted dimension builds a
//! model of the wrong shape against weights that are the right one, and the
//! failure surfaces as a load error far from its cause.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::tts::Error;

/// The `config.json` of a `Qwen3-TTS-12Hz-*-CustomVoice` checkpoint.
#[derive(Debug, Clone, Deserialize)]
pub struct ModelConfig {
    /// The talker, and nested within it the code predictor.
    #[serde(rename = "talker_config")]
    pub talker: TalkerConfig,
    /// Text-channel filler, held at every position whose content is codec.
    pub tts_pad_token_id: u32,
    /// Text-channel token opening the codec prefix.
    pub tts_bos_token_id: u32,
    /// Text-channel token closing the text content.
    pub tts_eos_token_id: u32,
}

/// The talker: a Qwen3 decoder over codec tokens, conditioned on text.
#[derive(Debug, Clone, Deserialize)]
pub struct TalkerConfig {
    /// Width of the decoder's residual stream.
    pub hidden_size: usize,
    /// Width of the text embedding before it is projected to `hidden_size`.
    pub text_hidden_size: usize,
    /// Number of decoder blocks.
    pub num_hidden_layers: usize,
    /// Query heads.
    pub num_attention_heads: usize,
    /// Key and value heads, fewer than the query heads under GQA.
    pub num_key_value_heads: usize,
    /// Width of one attention head, independent of `hidden_size`: the 0.6B
    /// checkpoint runs 16 heads of 128 over a 1024-wide stream.
    pub head_dim: usize,
    /// Width of the MLP's hidden layer.
    pub intermediate_size: usize,
    /// Codec vocabulary, which the talker both embeds and predicts over.
    pub vocab_size: usize,
    /// Text vocabulary.
    pub text_vocab_size: usize,
    /// Residual codebook groups per frame, the first from the talker and the
    /// rest from the code predictor.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the checkpoint's own field, read by the tests that build a checkpoint"
        )
    )]
    pub num_code_groups: usize,
    /// Epsilon of every RMS norm in the talker.
    pub rms_norm_eps: f64,
    /// Base frequency of the rotary embedding.
    pub rope_theta: f64,
    /// Longest position the checkpoint was trained to address.
    pub max_position_embeddings: usize,
    /// Codec token that ends generation.
    pub codec_eos_token_id: u32,
    /// Codec filler, held at every position whose content is text.
    pub codec_pad_id: u32,
    /// Codec token opening generation.
    pub codec_bos_id: u32,
    /// Codec token opening the conditioning preamble.
    pub codec_think_id: u32,
    /// Codec token opening the preamble when no language is given.
    pub codec_nothink_id: u32,
    /// Codec token opening the preamble's body.
    pub codec_think_bos_id: u32,
    /// Codec token closing the preamble's body.
    pub codec_think_eos_id: u32,
    /// Codec token per speaker name.
    #[serde(rename = "spk_id")]
    pub speaker_ids: BTreeMap<String, u32>,
    /// Codec token per language name.
    #[serde(rename = "codec_language_id")]
    pub language_ids: BTreeMap<String, u32>,
    /// The code predictor that completes each frame's residual groups.
    #[serde(rename = "code_predictor_config")]
    pub code_predictor: CodePredictorConfig,
}

/// The code predictor: a small decoder completing codec groups 1..N.
#[derive(Debug, Clone, Deserialize)]
pub struct CodePredictorConfig {
    /// Width of the residual stream. Where it equals the talker's, the
    /// checkpoint omits the projection between them.
    pub hidden_size: usize,
    /// Number of decoder blocks.
    pub num_hidden_layers: usize,
    /// Query heads.
    pub num_attention_heads: usize,
    /// Key and value heads.
    pub num_key_value_heads: usize,
    /// Width of one attention head.
    pub head_dim: usize,
    /// Width of the MLP's hidden layer.
    pub intermediate_size: usize,
    /// Vocabulary of one residual codebook.
    pub vocab_size: usize,
    /// Residual codebook groups per frame.
    pub num_code_groups: usize,
    /// Epsilon of every RMS norm in the code predictor.
    pub rms_norm_eps: f64,
    /// Base frequency of the rotary embedding.
    pub rope_theta: f64,
}

/// The `config.json` of a `Qwen3-TTS-Tokenizer-12Hz` checkpoint, the second
/// checkpoint a voice needs.
#[derive(Debug, Clone, Deserialize)]
pub struct SpeechTokenizerConfig {
    /// The decoder: the half turning codec tokens back into audio.
    #[serde(rename = "decoder_config")]
    pub decoder: VocoderConfig,
    /// The encoder, which this module does not run, read for the one dimension
    /// it states that the decoder's own half misstates.
    #[serde(rename = "encoder_config")]
    pub encoder: CodebookConfig,
    /// Audio samples one codec frame decodes to.
    pub decode_upsample_rate: usize,
    /// Samples per second of the audio the decoder produces, which is what a
    /// caller has to play it back at.
    pub output_sample_rate: u32,
}

/// Geometry of the residual codebooks, which encoder and decoder share.
#[derive(Debug, Clone, Deserialize)]
pub struct CodebookConfig {
    /// Width of one codebook entry.
    ///
    /// The decoder's half of the file states `codebook_dim` too, and states
    /// it wrongly: 512 is the width entries are projected *to*, while every
    /// `embedding_sum` tensor in the checkpoint is 256 wide. This is the copy
    /// the weights agree with.
    pub codebook_dim: usize,
}

/// The decoder of the speech tokenizer: a quantizer, a transformer, and the
/// convolutional stack that expands frames into samples.
#[derive(Debug, Clone, Deserialize)]
pub struct VocoderConfig {
    /// Width of the stream flowing between the quantizer, the transformer,
    /// and the convolutions.
    pub latent_dim: usize,
    /// Width the summed codebook entries are projected to.
    #[serde(rename = "vector_quantization_hidden_dimension")]
    pub quantizer_dim: usize,
    /// Entries in one codebook.
    pub codebook_size: usize,
    /// Codebooks per frame.
    pub num_quantizers: usize,
    /// Leading codebooks carrying meaning rather than residual detail; they
    /// are quantized apart from the rest, and dequantized apart too.
    pub num_semantic_quantizers: usize,
    /// Width of the pre-transformer's residual stream.
    pub hidden_size: usize,
    /// Number of pre-transformer blocks.
    pub num_hidden_layers: usize,
    /// Query heads.
    pub num_attention_heads: usize,
    /// Key and value heads, which here equal the query heads.
    pub num_key_value_heads: usize,
    /// Width of one attention head.
    pub head_dim: usize,
    /// Width of the pre-transformer MLP's hidden layer.
    pub intermediate_size: usize,
    /// Epsilon of every RMS norm in the pre-transformer.
    pub rms_norm_eps: f64,
    /// Base frequency of the rotary embedding.
    pub rope_theta: f64,
    /// Frames, counting itself, a query may attend back over.
    pub sliding_window: usize,
    /// Stride of each frame-rate upsampling stage, before the waveform ones.
    pub upsampling_ratios: Vec<usize>,
    /// Stride of each waveform upsampling stage.
    pub upsample_rates: Vec<usize>,
    /// Channels the first waveform stage starts from, halving per stage.
    pub decoder_dim: usize,
}

impl SpeechTokenizerConfig {
    /// Parses a speech tokenizer's `config.json`.
    ///
    /// # Errors
    ///
    /// The bytes are not JSON, state no value for a field the decoder's shape
    /// depends on, state an upsampling that does not multiply out to the
    /// frame's stated sample count, or leave no frame for a query to attend.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let config: Self = serde_json::from_slice(bytes).map_err(Error::Config)?;

        let derived = config.decoder.upsample_factor();
        if derived != config.decode_upsample_rate {
            return Err(Error::Inconsistent(format!(
                "the upsampling stages multiply out to {derived} samples per frame, \
                 but a frame is said to decode to {}",
                config.decode_upsample_rate
            )));
        }
        // A window of none forbids every pair, and softmax over a wholly
        // forbidden row is `NaN` rather than an error.
        if config.decoder.sliding_window == 0 {
            return Err(Error::Inconsistent(
                "an attention window of no frames leaves a query nothing to attend, \
                 not even itself"
                    .to_string(),
            ));
        }

        Ok(config)
    }
}

impl VocoderConfig {
    /// Audio samples one codec frame becomes.
    #[must_use]
    pub fn upsample_factor(&self) -> usize {
        self.upsampling_ratios
            .iter()
            .chain(&self.upsample_rates)
            .product()
    }

    /// Channels entering each waveform stage, and leaving the last: one more
    /// than there are stages, halving all the way down.
    #[must_use]
    pub fn channels(&self) -> Vec<usize> {
        (0..=self.upsample_rates.len())
            .map(|stage| self.decoder_dim >> stage)
            .collect()
    }
}

impl ModelConfig {
    /// Parses a checkpoint's `config.json`.
    ///
    /// # Errors
    ///
    /// The bytes are not JSON, or state no value for a field the model's
    /// shape depends on.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, Error> {
        serde_json::from_slice(bytes).map_err(Error::Config)
    }
}

impl TalkerConfig {
    /// The codec token voicing `name`, or `None` if the checkpoint has no
    /// such speaker.
    #[must_use]
    pub fn speaker_id(&self, name: &str) -> Option<u32> {
        self.speaker_ids.get(name).copied()
    }

    /// The codec token selecting `name`, or `None` if the checkpoint has no
    /// such language.
    #[must_use]
    pub fn language_id(&self, name: &str) -> Option<u32> {
        self.language_ids.get(name).copied()
    }
}

impl CodePredictorConfig {
    /// Groups the predictor completes, one fewer than the frame's groups
    /// because the talker supplies the first.
    #[must_use]
    pub const fn predicted_groups(&self) -> usize {
        self.num_code_groups - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG_0B6: &[u8] = include_bytes!("../../tests/fixtures/config-0b6.json");
    const CONFIG_TOKENIZER: &[u8] = include_bytes!("../../tests/fixtures/config-tokenizer.json");

    #[test]
    fn parses_the_shape_of_the_0b6_checkpoint() {
        let config = ModelConfig::from_json_bytes(CONFIG_0B6).expect("valid config");
        let talker = &config.talker;

        assert_eq!(talker.hidden_size, 1024);
        assert_eq!(talker.text_hidden_size, 2048);
        assert_eq!(talker.num_hidden_layers, 28);
        assert_eq!(talker.num_attention_heads, 16);
        assert_eq!(talker.num_key_value_heads, 8);
        assert_eq!(talker.head_dim, 128);
        assert_eq!(talker.num_attention_heads * talker.head_dim, 2048);
        assert_eq!(talker.num_key_value_heads * talker.head_dim, 1024);
        assert_eq!(talker.vocab_size, 3072);
        assert_eq!(talker.text_vocab_size, 151_936);
        assert_eq!(talker.num_code_groups, 16);
    }

    #[test]
    fn parses_the_code_predictor() {
        let config = ModelConfig::from_json_bytes(CONFIG_0B6).expect("valid config");
        let predictor = &config.talker.code_predictor;

        assert_eq!(predictor.hidden_size, 1024);
        assert_eq!(predictor.num_hidden_layers, 5);
        assert_eq!(predictor.vocab_size, 2048);
        assert_eq!(predictor.predicted_groups(), 15);
    }

    #[test]
    fn parses_the_control_tokens() {
        let config = ModelConfig::from_json_bytes(CONFIG_0B6).expect("valid config");
        let talker = &config.talker;

        assert_eq!(config.tts_pad_token_id, 151_671);
        assert_eq!(config.tts_bos_token_id, 151_672);
        assert_eq!(config.tts_eos_token_id, 151_673);
        assert_eq!(talker.codec_pad_id, 2148);
        assert_eq!(talker.codec_bos_id, 2149);
        assert_eq!(talker.codec_eos_token_id, 2150);
        assert_eq!(talker.codec_think_id, 2154);
        assert_eq!(talker.codec_nothink_id, 2155);
        assert_eq!(talker.codec_think_bos_id, 2156);
        assert_eq!(talker.codec_think_eos_id, 2157);
    }

    #[test]
    fn looks_up_speakers_and_languages() {
        let config = ModelConfig::from_json_bytes(CONFIG_0B6).expect("valid config");
        let talker = &config.talker;

        assert_eq!(talker.speaker_id("vivian"), Some(3065));
        assert_eq!(talker.language_id("chinese"), Some(2055));
        assert_eq!(talker.speaker_id("nobody"), None);
        assert_eq!(talker.language_id("zh"), None);
    }

    #[test]
    fn parses_the_shape_of_the_speech_tokenizer() {
        let config =
            SpeechTokenizerConfig::from_json_bytes(CONFIG_TOKENIZER).expect("valid config");
        let decoder = &config.decoder;

        assert_eq!(decoder.latent_dim, 1024);
        assert_eq!(decoder.quantizer_dim, 512);
        assert_eq!(decoder.codebook_size, 2048);
        assert_eq!(decoder.num_quantizers, 16);
        assert_eq!(decoder.hidden_size, 512);
        assert_eq!(decoder.num_hidden_layers, 8);
        assert_eq!(decoder.num_attention_heads, 16);
        assert_eq!(decoder.num_key_value_heads, 16);
        assert_eq!(decoder.head_dim, 64);
        assert_eq!(decoder.intermediate_size, 1024);
        assert_eq!(decoder.sliding_window, 72);
        assert_eq!(config.output_sample_rate, 24_000);
    }

    /// The decoder's own `codebook_dim` says 512, which no codebook tensor in
    /// the checkpoint is; the encoder's says the 256 they all are.
    #[test]
    fn takes_the_codebook_width_from_the_half_that_states_it_correctly() {
        let config =
            SpeechTokenizerConfig::from_json_bytes(CONFIG_TOKENIZER).expect("valid config");

        assert_eq!(config.encoder.codebook_dim, 256);
    }

    #[test]
    fn derives_the_waveform_stages_from_the_decoders_width() {
        let config =
            SpeechTokenizerConfig::from_json_bytes(CONFIG_TOKENIZER).expect("valid config");
        let decoder = &config.decoder;

        assert_eq!(decoder.upsampling_ratios, [2, 2]);
        assert_eq!(decoder.upsample_rates, [8, 5, 4, 3]);
        assert_eq!(decoder.channels(), [1536, 768, 384, 192, 96]);
        assert_eq!(decoder.upsample_factor(), 1920);
        assert_eq!(decoder.upsample_factor(), config.decode_upsample_rate);
    }

    /// The tokenizer fixture as text, for the tests that need to contradict
    /// one of its fields.
    fn tokenizer_json() -> String {
        String::from_utf8(CONFIG_TOKENIZER.to_vec()).expect("utf-8 fixture")
    }

    #[test]
    fn an_upsampling_that_does_not_reach_the_frames_samples_is_an_error() {
        let disagreeing = tokenizer_json().replace(
            "\"decode_upsample_rate\": 1920",
            "\"decode_upsample_rate\": 960",
        );

        let error = SpeechTokenizerConfig::from_json_bytes(disagreeing.as_bytes())
            .expect_err("an upsampling that does not multiply out");

        assert!(format!("{error}").contains("1920"), "{error}");
    }

    /// The mask a window of none builds forbids every pair, and softmax over a
    /// forbidden row is `NaN` rather than a panic — so this has to be caught
    /// where the number enters, not where it is used.
    #[test]
    fn an_attention_window_of_no_frames_is_an_error() {
        let airless = tokenizer_json().replace("\"sliding_window\": 72", "\"sliding_window\": 0");

        let error = SpeechTokenizerConfig::from_json_bytes(airless.as_bytes())
            .expect_err("a window of no frames");

        assert!(format!("{error}").contains("nothing to attend"), "{error}");
    }

    #[test]
    fn a_missing_dimension_is_an_error() {
        let error = ModelConfig::from_json_bytes(br#"{"talker_config": {}}"#)
            .expect_err("no dimensions given");

        assert!(format!("{error}").contains("hidden_size"), "{error}");
    }
}

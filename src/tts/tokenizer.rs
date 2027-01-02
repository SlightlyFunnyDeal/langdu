//! Text, turned into the token ids a model reads and back again.
//!
//! The talker was trained to read a sentence inside a chat template, so for it
//! the template is the contract rather than the raw encoding: a caller hands
//! over a sentence and receives it already split into the positions the prompt
//! lays out. A model that answers in text encodes and decodes whole strings
//! instead, and builds its own template out of the control tokens this
//! recognises.

use std::fmt;

use tokenizers::{DecodeOptions, EncodeOptions, Encoding, Tokenizer};

use crate::tts::Error;

/// Opens the template, and is carried into the prompt as its first positions.
const TEMPLATE_HEAD: &str = "<|im_start|>assistant\n";
/// Closes the template. The prompt ends in codec control positions instead, so
/// these tokens are encoded only to be recognised and dropped.
const TEMPLATE_TAIL: &str = "<|im_end|>\n<|im_start|>assistant\n";
/// The template is built from these, and a tokenizer that does not know them
/// would spell them out as ordinary text.
const TEMPLATE_TOKENS: [&str; 2] = ["<|im_start|>", "<|im_end|>"];

/// A sentence, split as the prompt consumes it.
#[derive(Debug, Clone)]
pub struct PromptTokens {
    /// The template's opening tokens, which the prompt carries verbatim on the
    /// text channel with nothing on the codec channel beside them.
    pub role: Vec<u32>,
    /// The sentence itself.
    pub content: Vec<u32>,
}

/// The checkpoint's text tokenizer.
pub struct TextTokenizer {
    inner: Tokenizer,
    head: Vec<u32>,
    tail: Vec<u32>,
}

/// The library's tokenizer has no `Debug` of its own.
impl fmt::Debug for TextTokenizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextTokenizer")
            .field("head", &self.head)
            .field("tail", &self.tail)
            .finish_non_exhaustive()
    }
}

impl TextTokenizer {
    /// Reads a `tokenizer.json`.
    ///
    /// The template's own tokens are encoded here, once, so that what
    /// [`Self::encode_prompt`] slices off is what this tokenizer says the
    /// template is rather than a count written down beside it.
    ///
    /// # Errors
    ///
    /// The bytes are not a tokenizer definition, the template does not encode,
    /// or the vocabulary lacks the control tokens the template is built from —
    /// which is how a `tokenizer.json` belonging to some other model announces
    /// itself, since it would spell those tokens out as text and shift every
    /// position after them.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let inner = tokenizers::from_bytes(bytes)
            .map_err(|source| Error::Tokenizer(format!("{source}")))?;

        for token in TEMPLATE_TOKENS {
            control_id(&inner, token)?;
        }

        Ok(Self {
            head: encode(&inner, TEMPLATE_HEAD)?,
            tail: encode(&inner, TEMPLATE_TAIL)?,
            inner,
        })
    }

    /// Encodes `text` inside the chat template, split into the role prefix the
    /// prompt keeps and the sentence it reads.
    ///
    /// # Errors
    ///
    /// The text does not encode, or the framing did not survive being encoded
    /// around it — a merge reaching across the template's boundary, which
    /// would put the sentence's first tokens somewhere other than where this
    /// slices them from.
    pub fn encode_prompt(&self, text: &str) -> Result<PromptTokens, Error> {
        let ids = encode(
            &self.inner,
            &format!("{TEMPLATE_HEAD}{text}{TEMPLATE_TAIL}"),
        )?;

        let framed = ids.len() >= self.head.len() + self.tail.len()
            && ids.starts_with(&self.head)
            && ids.ends_with(&self.tail);
        if !framed {
            return Err(Error::Tokenizer(
                "the chat template did not survive being encoded around the sentence".to_string(),
            ));
        }

        Ok(PromptTokens {
            role: self.head.clone(),
            content: ids[self.head.len()..ids.len() - self.tail.len()].to_vec(),
        })
    }

    /// The id of a control token, for a caller building a template of its own.
    ///
    /// Asking is also how a caller states what it needs of the file: a model
    /// whose template is spelled with tokens this vocabulary lacks would have
    /// them written out as text, shifting every position after them, so the
    /// question is answered as a refusal rather than as `None`.
    ///
    /// # Errors
    ///
    /// The vocabulary has no such token.
    pub fn control(&self, token: &str) -> Result<u32, Error> {
        control_id(&self.inner, token)
    }

    /// Encodes text as it stands, control tokens recognised as themselves.
    ///
    /// # Errors
    ///
    /// The text does not encode.
    pub fn encode(&self, text: &str) -> Result<Vec<u32>, Error> {
        encode(&self.inner, text)
    }

    /// Reads tokens back as the text they spell.
    ///
    /// Control tokens are left out rather than spelled: what a model says is
    /// what it said, and the tokens framing it belong to the template.
    ///
    /// # Errors
    ///
    /// The ids do not decode.
    pub fn decode(&self, ids: &[u32]) -> Result<String, Error> {
        self.inner
            .decode(ids, &DecodeOptions::default())
            .map_err(|source| Error::Tokenizer(format!("{source}")))
    }
}

/// The id of a control token, or a refusal naming it.
fn control_id(tokenizer: &Tokenizer, token: &str) -> Result<u32, Error> {
    tokenizer.token_to_id(token).ok_or_else(|| {
        Error::Tokenizer(format!(
            "this tokenizer.json has no {token} token, so it is not the one \
             the checkpoint was trained with"
        ))
    })
}

fn encode(tokenizer: &Tokenizer, text: &str) -> Result<Vec<u32>, Error> {
    tokenizer
        .encode(text, &EncodeOptions::no_specials())
        .wait()
        .map(|encoded| encoded.iter().flat_map(Encoding::ids).copied().collect())
        .map_err(|source| Error::Tokenizer(format!("{source}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKENIZER_SMALL: &[u8] = include_bytes!("../../tests/fixtures/tokenizer-small.json");

    fn tokenizer() -> TextTokenizer {
        TextTokenizer::from_json_bytes(TOKENIZER_SMALL).expect("valid tokenizer")
    }

    #[test]
    fn the_template_frames_the_sentence() {
        let tokenizer = tokenizer();

        let prompt = tokenizer.encode_prompt("讀書").expect("encodes");

        assert_eq!(prompt.role, [0, 3, 2]);
        assert_eq!(prompt.content, [5, 6]);
    }

    #[test]
    fn an_empty_sentence_encodes_to_no_content() {
        let tokenizer = tokenizer();

        let prompt = tokenizer.encode_prompt("").expect("encodes");

        assert_eq!(prompt.role, [0, 3, 2]);
        assert_eq!(prompt.content, [] as [u32; 0]);
    }

    /// A tokenizer without the template's control tokens spells them out as
    /// text, shifting every position after them. Nothing downstream can tell
    /// that apart from a sentence that simply starts oddly, so it is caught
    /// where the file is read.
    #[test]
    fn a_tokenizer_that_does_not_know_the_template_is_an_error() {
        let stripped = String::from_utf8(TOKENIZER_SMALL.to_vec())
            .expect("utf-8 fixture")
            .replace("<|im_start|>", "<|unrelated|>");

        let error = TextTokenizer::from_json_bytes(stripped.as_bytes())
            .expect_err("the template's tokens are absent");

        assert!(format!("{error}").contains("<|im_start|>"), "{error}");
    }

    /// The translator's own template is spelled with tokens the talker's is
    /// not, so what a file must hold is what its caller asks of it rather than
    /// one list checked when it is read.
    #[test]
    fn a_control_token_this_file_lacks_is_refused_by_name() {
        let tokenizer = tokenizer();

        let known = tokenizer.control("<|im_end|>").expect("a control token");
        let error = tokenizer.control("<think>").expect_err("no thinking here");

        assert_eq!(known, 1);
        assert!(format!("{error}").contains("<think>"), "{error}");
    }

    #[test]
    fn text_encodes_and_decodes_back() {
        let tokenizer = tokenizer();

        let ids = tokenizer.encode("讀書").expect("encodes");

        assert_eq!(ids, [5, 6]);
        assert_eq!(tokenizer.decode(&ids).expect("decodes"), "讀書");
    }

    /// A translation is what the model said, not the template that framed it.
    #[test]
    fn decoding_leaves_the_control_tokens_out() {
        let tokenizer = tokenizer();

        let said = tokenizer.decode(&[0, 5, 6, 1]).expect("decodes");

        assert_eq!(said, "讀書");
    }

    #[test]
    fn bytes_that_are_not_a_tokenizer_are_an_error() {
        let error = TextTokenizer::from_json_bytes(b"{}").expect_err("not a tokenizer");

        assert!(matches!(error, Error::Tokenizer(_)), "{error}");
    }
}

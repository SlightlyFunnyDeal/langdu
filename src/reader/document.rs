//! A text with its sentences and words already found.

use std::ops::Range;

use crate::reader::book::Block;

/// One sentence: where it sits in the document, and where its words sit.
///
/// Both are byte spans into the document's text, so a frontend slices rather
/// than copies, and highlighting the sentence being spoken is the same span
/// that was handed to the voice.
#[derive(Debug, Clone)]
pub struct Sentence {
    span: Range<usize>,
    words: Vec<Range<usize>>,
}

impl Sentence {
    pub(crate) const fn new(span: Range<usize>, words: Vec<Range<usize>>) -> Self {
        Self { span, words }
    }

    /// Where the sentence sits in the document's text.
    #[must_use]
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// Where each of its words sits, in order. The spans tile the sentence.
    #[must_use]
    pub fn words(&self) -> &[Range<usize>] {
        &self.words
    }
}

/// A text, cut into sentences and words once, when it was read.
#[derive(Debug, Default)]
pub struct Document {
    text: String,
    sentences: Vec<Sentence>,
    blocks: Vec<Block>,
}

impl Document {
    /// Its text and blocks, its sentences let go, to be read again.
    pub(crate) fn into_layout(self) -> (String, Vec<Block>) {
        (self.text, self.blocks)
    }

    pub(crate) const fn new(text: String, sentences: Vec<Sentence>, blocks: Vec<Block>) -> Self {
        Self {
            text,
            sentences,
            blocks,
        }
    }

    /// The text as it was read, unchanged.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Its sentences, in order. These are what a voice is handed one at a
    /// time.
    #[must_use]
    pub fn sentences(&self) -> &[Sentence] {
        &self.sentences
    }

    /// Its blocks, in order: the paragraphs, headings, quotations, and
    /// pictures the text was laid out as. A pasted text is its lines.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Which sentence a byte falls in, or `None` for a byte between
    /// sentences - the whitespace that splitting dropped.
    ///
    /// An index rather than the sentence itself, because reading aloud starts
    /// at one and carries on to the next.
    #[must_use]
    pub fn sentence_at(&self, byte: usize) -> Option<usize> {
        let index = self
            .sentences
            .partition_point(|sentence| sentence.span.end <= byte);
        (self.sentences.get(index)?.span.start <= byte).then_some(index)
    }

    /// The span of the word a byte falls in, which is what a popup looks up.
    /// `None` between sentences.
    ///
    /// Words tile their sentence, whitespace and punctuation included, so a
    /// byte anywhere inside one lands on a span; whether that span means
    /// anything is the dictionary's answer, not this one's.
    #[must_use]
    #[cfg(test)]
    pub fn word_at(&self, byte: usize) -> Option<Range<usize>> {
        let sentence = &self.sentences[self.sentence_at(byte)?];
        let index = sentence.words.partition_point(|word| word.end <= byte);
        sentence.words.get(index).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `你好。 世界！` - two sentences with a space between them, so there is
    /// a gap for a byte to fall into.
    fn document() -> Document {
        let text = "你好。 世界！".to_owned();
        let sentences = vec![
            Sentence::new(0..9, vec![0..6, 6..9]),
            Sentence::new(10..19, vec![10..16, 16..19]),
        ];
        Document::new(text, sentences, vec![Block::paragraph(0..19)])
    }

    #[test]
    fn a_sentence_slices_out_of_the_text_it_came_from() {
        let document = document();
        let spoken: Vec<&str> = document
            .sentences()
            .iter()
            .map(|sentence| &document.text()[sentence.span()])
            .collect();
        assert_eq!(spoken, ["你好。", "世界！"]);
    }

    #[test]
    fn a_byte_inside_a_sentence_finds_that_sentence() {
        let document = document();
        for (byte, sentence) in [(0, 0), (3, 0), (8, 0), (10, 1), (18, 1)] {
            assert_eq!(document.sentence_at(byte), Some(sentence), "byte {byte}");
        }
    }

    #[test]
    fn a_byte_between_sentences_finds_nothing() {
        assert_eq!(document().sentence_at(9), None);
    }

    #[test]
    fn a_byte_past_the_end_finds_nothing() {
        let document = document();
        assert_eq!(document.sentence_at(19), None);
        assert_eq!(document.sentence_at(usize::MAX), None);
    }

    #[test]
    fn a_document_with_no_sentence_finds_nothing_anywhere() {
        let empty = Document::new(String::new(), Vec::new(), Vec::new());
        assert_eq!(empty.sentence_at(0), None);
    }
}

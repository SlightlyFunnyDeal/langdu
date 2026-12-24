//! The dictionaries and the segmenter together, and reading a text with
//! them.

use std::borrow::Cow;
use std::ops::Range;

#[cfg(test)]
use crate::dictionary::{CEDICT, Error};
use crate::dictionary::{Dictionary, EntryRef};

use crate::reader::book::{Block, Chapter};
use crate::reader::document::{Document, Sentence};
use crate::reader::pinyin::render_pinyin;
use crate::reader::readings::common;
use crate::reader::segmenter::Segmenter;
use crate::reader::sentence::split_sentences;
use crate::reader::spoken;

/// Everything a frontend needs to show a text: the dictionaries, and the
/// segmenter built from their headwords.
#[derive(Debug)]
pub struct Reader {
    dictionaries: Vec<Dictionary>,
    /// Which of them is CC-CEDICT, which is kept whether or not it is
    /// enabled: its readings are what a word is timed and shown by, and its
    /// pairs are what a voice's text is rewritten through.
    cedict: usize,
    is_cedict_enabled: bool,
    /// Its lexicon is the headwords of the dictionaries a card offers.
    pub(super) segmenter: Segmenter,
}

/// What one dictionary holds for a word.
#[derive(Debug, Clone)]
pub struct Found<'a> {
    /// The dictionary's name.
    pub dictionary: &'a str,
    /// Whether its readings are shown as they are written, being in
    /// something other than pinyin.
    pub is_as_written: bool,
    /// Its entries for the word, exact matches first.
    pub entries: Vec<EntryRef<'a>>,
}

impl Reader {
    /// Reads a CC-CEDICT file into a reader that answers from it alone.
    ///
    /// # Errors
    ///
    /// If the bytes are not a CC-CEDICT file this module can read.
    #[cfg(test)]
    pub fn load(cedict: &[u8]) -> Result<Self, Error> {
        let cedict = Dictionary::from_cedict(cedict, CEDICT)?;
        Ok(Self::gathered(0, true, [(0, cedict)]).expect("CC-CEDICT arrived"))
    }

    /// A reader over the dictionaries in `arrivals`, each with its place on
    /// the shelf, taken in whatever order they arrive: the lexicon takes the
    /// headwords of each one a card offers as it comes, and a cut is the
    /// same whatever order they came in. The one at `cedict` is CC-CEDICT,
    /// offered while `is_cedict_enabled`; there is no reader without it. A
    /// dictionary the reader disabled is not among them: nothing reads one
    /// until it is enabled, which takes a reader gathered again.
    #[must_use]
    pub fn gathered(
        cedict: usize,
        is_cedict_enabled: bool,
        arrivals: impl IntoIterator<Item = (usize, Dictionary)>,
    ) -> Option<Self> {
        let mut segmenter = Segmenter::new([]);
        let mut placed = Vec::new();
        for (at, dictionary) in arrivals {
            if at != cedict || is_cedict_enabled {
                segmenter.add(dictionary.keys());
            }
            placed.push((at, dictionary));
        }
        // Stable, so two given one place keep the order they arrived in.
        placed.sort_by_key(|&(at, _)| at);
        let cedict = placed.iter().position(|&(at, _)| at == cedict)?;
        Some(Self {
            dictionaries: placed
                .into_iter()
                .map(|(_, dictionary)| dictionary)
                .collect(),
            cedict,
            is_cedict_enabled,
            segmenter,
        })
    }

    /// The dictionaries a card offers and the lexicon holds, in shelf order.
    fn offered(&self) -> impl Iterator<Item = &Dictionary> {
        self.dictionaries
            .iter()
            .enumerate()
            .filter(|&(at, _)| at != self.cedict || self.is_cedict_enabled)
            .map(|(_, dictionary)| dictionary)
    }

    /// Splits a text into sentences and each sentence into words, once.
    ///
    /// A text given this way has no layout of its own, so it is read under
    /// the one [`Block::lines`] finds for it - the same layout a chapter
    /// made of that text carries.
    #[must_use]
    pub fn read(&self, text: String) -> Document {
        let blocks = Block::lines(&text);
        self.read_blocks(text, blocks)
    }

    /// The same, for a chapter that arrived with a layout already found.
    #[must_use]
    pub fn read_chapter(&self, chapter: &Chapter) -> Document {
        self.read_blocks(chapter.text.clone(), chapter.blocks.clone())
    }

    /// The same text as `document`, its layout kept, read again through
    /// this reader's dictionaries.
    #[must_use]
    pub fn reread(&self, document: Document) -> Document {
        let (text, blocks) = document.into_layout();
        self.read_blocks(text, blocks)
    }

    /// Where each word of `text` sits in it, cut as a sentence of a page
    /// is. The spans tile the text.
    #[must_use]
    pub fn words(&self, text: &str) -> Vec<Range<usize>> {
        self.segmenter.segment(text)
    }

    fn read_blocks(&self, text: String, blocks: Vec<Block>) -> Document {
        let sentences = split_sentences(&text)
            .into_iter()
            .map(|span| {
                let words = self
                    .segmenter
                    .segment(&text[span.clone()])
                    .into_iter()
                    .map(|word| span.start + word.start..span.start + word.end)
                    .collect();
                Sentence::new(span, words)
            })
            .collect();
        Document::new(text, sentences, blocks)
    }

    /// What each enabled dictionary holds for a word, leaving out those that
    /// hold nothing. Empty for a word none holds. They come in the order
    /// `order` names them, which may have changed since the reader was built;
    /// those it does not name come last, in the order they were built in.
    #[must_use]
    pub fn look_up(&self, word: &str, order: &[&str]) -> Vec<Found<'_>> {
        let mut found: Vec<Found<'_>> = self
            .offered()
            .filter_map(|dictionary| {
                let entries = dictionary.look_up(word);
                (!entries.is_empty()).then(|| Found {
                    dictionary: dictionary.name(),
                    is_as_written: dictionary.is_as_written(),
                    entries,
                })
            })
            .collect();
        // Stable, which is what keeps the unnamed in the order built in.
        found.sort_by_cached_key(|found| {
            order
                .iter()
                .position(|&name| name == found.dictionary)
                .unwrap_or(usize::MAX)
        });
        found
    }

    /// A word's reading, for a line that has room for one: CC-CEDICT's in
    /// tone marks where it holds the word, enabled or not; otherwise the
    /// first an enabled dictionary gives in pinyin, in tone marks; otherwise
    /// the first one gives in anything else, as it is written. Which is first
    /// is by `order`, as [`Reader::look_up`] takes it.
    #[must_use]
    pub fn reading(&self, word: &str, order: &[&str]) -> Option<String> {
        if let Some(pinyin) = self.pinyin(word) {
            return Some(render_pinyin(pinyin));
        }
        let found = self.look_up(word, order);
        let first = |is_as_written: bool| {
            found
                .iter()
                .filter(|found| found.is_as_written == is_as_written)
                .flat_map(|found| found.entries.iter().copied())
                .find_map(EntryRef::reading)
        };
        first(false)
            .map(render_pinyin)
            .or_else(|| first(true).map(str::to_owned))
    }

    /// The numbered reading a word commonly has in CC-CEDICT, one syllable
    /// to a space.
    #[must_use]
    pub fn pinyin(&self, word: &str) -> Option<&str> {
        let entries = self.cedict().look_up(word).into_iter();
        common(word, entries.filter_map(EntryRef::reading))
    }

    /// A word for a voice whose lexicon is Simplified: the Simplified
    /// headword of the CC-CEDICT entry it is the Traditional form of, so
    /// the voice reads it as a word rather than a character at a time, a
    /// word it does not hold folded, and everything else as it was.
    #[must_use]
    pub fn simplified<'a>(&'a self, word: &'a str) -> Cow<'a, str> {
        spoken::simplified(word, self.cedict())
    }

    /// A word for a voice whose lexicon is Traditional: the Traditional
    /// headword of the CC-CEDICT entry it is the Simplified form of, a
    /// word no entry is spelled as taken a character at a time, and
    /// everything else as it was.
    #[must_use]
    pub fn traditional<'a>(&'a self, word: &'a str) -> Cow<'a, str> {
        spoken::traditional(word, self.cedict())
    }

    pub(crate) fn cedict(&self) -> &Dictionary {
        &self.dictionaries[self.cedict]
    }
}

#[cfg(test)]
mod tests {

    use crate::dictionary::{Body, Builder, RunKind};

    use super::*;
    use crate::reader::book::BlockKind;
    use crate::reader::test_fixture::{dictionary as cedict, reader};

    #[test]
    fn a_text_reads_into_sentences_of_words() {
        let reader = reader();
        let document = reader.read("你好。今天天氣很好！".to_owned());
        let spoken: Vec<&str> = document
            .sentences()
            .iter()
            .map(|sentence| &document.text()[sentence.span()])
            .collect();
        assert_eq!(spoken, ["你好。", "今天天氣很好！"]);

        let words: Vec<&str> = document.sentences()[1]
            .words()
            .iter()
            .map(|word| &document.text()[word.clone()])
            .collect();
        assert_eq!(words, ["今天", "天氣", "很", "好", "！"]);
    }

    #[test]
    fn word_spans_point_into_the_whole_text_not_the_sentence() {
        let reader = reader();
        let document = reader.read("你好。世界".to_owned());
        let world = document.word_at(9).expect("a word covers that byte");
        assert_eq!(&document.text()[world], "世界");
    }

    /// The tiling `word_at` leans on: whitespace inside a sentence is a word
    /// of its own, so no byte of a sentence falls between words.
    #[test]
    fn whitespace_inside_a_sentence_is_a_span_like_any_other() {
        let reader = reader();
        let document = reader.read("你好 世界。".to_owned());
        let space = document.word_at(6).expect("the space is covered");
        assert_eq!(&document.text()[space], " ");
        for byte in 0..document.text().len() {
            assert!(
                document.word_at(byte).is_some(),
                "byte {byte} fell in a gap"
            );
        }
    }

    #[test]
    fn a_word_found_in_a_document_looks_up() {
        let reader = reader();
        let document = reader.read("今天天氣很好".to_owned());
        let span = document.word_at(6).expect("a word covers that byte");
        let found = reader.look_up(&document.text()[span], &[]);
        assert_eq!(found[0].dictionary, CEDICT);
        let lines: Vec<String> = found[0].entries[0]
            .lines()
            .map(|line| line.text())
            .collect();
        assert_eq!(lines, ["1. weather"]);
    }

    #[test]
    fn an_empty_text_reads_into_nothing() {
        let document = reader().read(String::new());
        assert!(document.sentences().is_empty());
    }

    /// A pasted text has no layout of its own, so its lines are what a
    /// frontend has to style by.
    #[test]
    fn every_non_blank_line_of_a_pasted_text_is_a_paragraph() {
        let document = reader().read("床前明月光\n\n  疑是地上霜  \n".to_owned());

        let blocks: Vec<&str> = document
            .blocks()
            .iter()
            .map(|block| &document.text()[block.span.clone()])
            .collect();
        assert_eq!(blocks, ["床前明月光", "疑是地上霜"]);
        assert!(
            document
                .blocks()
                .iter()
                .all(|block| block.kind == BlockKind::Paragraph)
        );
    }

    /// The one reading path: a pasted text is read as the chapter it makes,
    /// so nothing can drift between the two ways in.
    #[test]
    fn a_pasted_text_reads_as_the_chapter_it_makes() {
        let reader = reader();
        let text = "床前明月光\n\n  疑是地上霜  \n舉頭望明月。".to_owned();

        let pasted = reader.read(text.clone());
        let chaptered = reader.read_chapter(&Chapter::from_text(text));

        assert_eq!(pasted.text(), chaptered.text());
        assert_eq!(pasted.blocks(), chaptered.blocks());
        let spans = |document: &Document| -> Vec<(Range<usize>, Vec<Range<usize>>)> {
            document
                .sentences()
                .iter()
                .map(|sentence| (sentence.span(), sentence.words().to_vec()))
                .collect()
        };
        assert_eq!(spans(&pasted), spans(&chaptered));
    }

    #[test]
    fn a_chapter_keeps_the_layout_it_arrived_with() {
        let chapter = Chapter {
            title: Some("第一章".to_owned()),
            text: "傾城之戀\n今天天氣很好。".to_owned(),
            blocks: vec![
                Block {
                    kind: BlockKind::Heading(1),
                    span: 0..12,
                },
                Block::paragraph(13..34),
            ],
        };

        let document = reader().read_chapter(&chapter);

        assert_eq!(document.text(), chapter.text);
        assert_eq!(document.blocks(), chapter.blocks);
        assert_eq!(document.sentences().len(), 2);
    }

    /// What lets a frontend style a heading and a voice speak a sentence
    /// without the two disagreeing about where either begins: blocks are
    /// separated by the newline the splitter already cuts on.
    #[test]
    fn no_sentence_crosses_a_block() {
        let reader = reader();
        let chapter = Chapter {
            title: None,
            text: "沒有標點\n今天天氣很好。你好。".to_owned(),
            blocks: vec![Block::paragraph(0..12), Block::paragraph(13..46)],
        };

        for document in [
            reader.read("沒有標點\n今天天氣很好。你好。".to_owned()),
            reader.read_chapter(&chapter),
        ] {
            for sentence in document.sentences() {
                let span = sentence.span();
                assert!(
                    document
                        .blocks()
                        .iter()
                        .any(|block| block.span.start <= span.start && span.end <= block.span.end),
                    "{:?} spans two blocks",
                    &document.text()[span]
                );
            }
        }
    }

    /// A dictionary whose headwords are Simplified only, as ABC's are.
    fn simplified_only() -> Dictionary {
        let mut builder = Builder::new("簡體");
        for (headword, reading, sense) in [
            ("银行家", "yínhángjiā", "banker"),
            ("天气", "tiānqì", "the weather, here"),
        ] {
            let mut body = Body::new();
            body.push(RunKind::Plain, sense);
            builder
                .push([headword], Some(reading), body)
                .expect("it fits");
        }
        builder.finish().expect("it holds entries").dictionary
    }

    fn shelf(cedict_enabled: bool) -> Reader {
        Reader::gathered(1, cedict_enabled, [(0, simplified_only()), (1, cedict())])
            .expect("CC-CEDICT arrived")
    }

    fn words(reader: &Reader, text: &str) -> Vec<String> {
        let document = reader.read(text.to_owned());
        document.sentences()[0]
            .words()
            .iter()
            .map(|word| document.text()[word.clone()].to_owned())
            .collect()
    }

    #[test]
    fn a_simplified_only_dictionary_splits_and_answers_for_a_traditional_text() {
        let reader = shelf(true);
        assert_eq!(words(&reader, "銀行家很好"), ["銀行家", "很", "好"]);
        assert_eq!(reader.look_up("銀行家", &[])[0].dictionary, "簡體");
    }

    #[test]
    fn a_disabled_cedict_reaches_neither_a_card_nor_the_lexicon() {
        let reader = shelf(false);
        assert_eq!(reader.look_up("天氣", &[])[0].dictionary, "簡體");
        assert_eq!(words(&reader, "朗讀很好"), ["朗", "讀", "很", "好"]);
    }

    #[test]
    fn a_disabled_cedict_still_gives_readings_and_the_voice_its_pairs() {
        let reader = shelf(false);
        assert!(reader.look_up("你好", &[]).is_empty());
        assert_eq!(reader.pinyin("你好"), Some("ni3 hao3"));
        assert_eq!(reader.reading("你好", &[]).as_deref(), Some("nǐ hǎo"));
        assert_eq!(reader.simplified("朗讀"), "朗读");
    }

    #[test]
    fn a_reading_falls_back_to_the_first_dictionary_that_gives_one() {
        let reader = shelf(true);
        assert_eq!(reader.reading("天氣", &[]).as_deref(), Some("tiān qì"));
        assert_eq!(reader.reading("銀行家", &[]).as_deref(), Some("yínhángjiā"));
        assert_eq!(reader.pinyin("銀行家"), None);
    }

    /// 銀行家 is the added dictionary's alone and 你好 CC-CEDICT's, so the
    /// sentence cuts whole only on both.
    #[test]
    fn dictionaries_are_shelved_by_place_and_cut_alike_whatever_their_order() {
        let in_order = shelf(true);
        let reversed = Reader::gathered(1, true, [(1, cedict()), (0, simplified_only())])
            .expect("CC-CEDICT arrived");
        for reader in [&in_order, &reversed] {
            let found = reader.look_up("天氣", &[]);
            let names: Vec<&str> = found.iter().map(|found| found.dictionary).collect();
            assert_eq!(names, ["簡體", CEDICT]);
            assert_eq!(words(reader, "銀行家你好"), ["銀行家", "你好"]);
            // Two cuts of two words tie; the longer first word takes it.
            assert_eq!(words(reader, "今天氣"), ["今天", "氣"]);
        }
    }

    #[test]
    fn there_is_no_reader_without_cedict() {
        assert!(Reader::gathered(1, true, [(0, simplified_only())]).is_none());
    }
}

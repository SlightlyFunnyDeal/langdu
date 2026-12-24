//! What the reader is reading.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use crate::reader::{
    BlockKind, Chapter, Document, Reader, Run, Sentence, render_pinyin, syllable_tone,
};
use bevy_ecs::prelude::Resource;

use crate::ui::reading::layout::{COLUMN_WIDTH, Laid, Syllable, syllables_over};
use crate::ui::text::glyph_width;

/// The dictionary and the text being read through it.
#[derive(Debug, Resource)]
pub struct Reading {
    /// Shared with the Kokoro voice, which reads its sentences through it.
    reader: Arc<Reader>,
    document: Document,
    words: Vec<Range<usize>>,
    focusable: Vec<Range<usize>>,
    headings: Vec<Range<usize>>,
    syllables: OnceLock<Arc<[Syllable]>>,
    /// Whether the text is the last one read again, rather than a new one.
    is_reread: bool,
}

impl Reading {
    /// A reader with nothing to read yet.
    pub fn new(reader: Arc<Reader>) -> Self {
        let mut reading = Self {
            document: reader.read(String::new()),
            reader,
            words: Vec::new(),
            focusable: Vec::new(),
            headings: Vec::new(),
            syllables: OnceLock::new(),
            is_reread: false,
        };
        reading.index();
        reading
    }

    /// Reads `text`, replacing whatever was being read.
    ///
    /// A text with no layout of its own, which the reader lays out the way
    /// a chapter made of it would be.
    pub fn open(&mut self, text: String) {
        self.document = self.reader.read(text);
        self.is_reread = false;
        self.index();
    }

    /// Reads `chapter`, keeping the layout it arrived with.
    pub fn open_chapter(&mut self, chapter: &Chapter) {
        self.document = self.reader.read_chapter(chapter);
        self.is_reread = false;
        self.index();
    }

    /// Reads the same text again through `reader`, its blocks kept and its
    /// words cut again, as the dictionaries changed.
    pub fn reread(&mut self, reader: Arc<Reader>) {
        let document = std::mem::take(&mut self.document);
        self.reader = reader;
        self.document = self.reader.reread(document);
        self.is_reread = true;
        self.index();
    }

    /// Whether the text is the last one read again through other
    /// dictionaries, rather than a new one, which a voice reads on through.
    pub const fn is_reread(&self) -> bool {
        self.is_reread
    }

    /// Where the headings of the text sit, found once when it is read.
    ///
    /// A page is drawn many times a second while a voice reads, and a
    /// chapter holds thousands of blocks; walking them per redraw to
    /// answer a question the text settled would be that walk per frame.
    pub fn headings(&self) -> &[Range<usize>] {
        &self.headings
    }

    /// Walks the new document once, keeping the spans everything else
    /// works from: every word in reading order, the ones a focus may rest
    /// on, and where the headings are.
    fn index(&mut self) {
        self.words = self
            .document
            .sentences()
            .iter()
            .flat_map(Sentence::words)
            .cloned()
            .collect();
        self.focusable = self
            .words
            .iter()
            .filter(|span| self.is_word(span))
            .cloned()
            .collect();
        self.headings = self
            .document
            .blocks()
            .iter()
            .filter(|block| matches!(block.kind, BlockKind::Heading(_)))
            .map(|block| block.span.clone())
            .collect();
        self.syllables = OnceLock::new();
    }

    /// Each Chinese character the dictionary reads of `words`, which follow
    /// on with nothing between them, with its syllable and tone as a
    /// textbook writes them: 一 and 不 in the tone they are said in.
    fn syllables_in(&self, words: &[Range<usize>]) -> Vec<Syllable> {
        let mut run = Run::default();
        let mut cited = Vec::new();
        for span in words {
            let word = self.word(span);
            let syllables = self.reader.syllables(word);
            let tones = syllables
                .iter()
                .map(|syllable| syllable.and_then(syllable_tone));
            run.push(word, tones);
            let characters = word.char_indices().zip(syllables);
            cited.extend(
                characters
                    .map(|((at, character), numbered)| (span.start + at, character, numbered)),
            );
        }
        cited
            .into_iter()
            .zip(run.written())
            // A Chinese character, not a letter of a Latin word the
            // dictionary also spells.
            .filter(|((_, character, _), _)| glyph_width(*character) == COLUMN_WIDTH)
            .filter_map(|((start, character, numbered), tone)| {
                Some(Syllable {
                    span: start..start + character.len_utf8(),
                    pinyin: render_pinyin(&retoned(numbered?, tone)).into(),
                    tone,
                })
            })
            .collect()
    }

    /// The characters with a reading that `drawn` holds.
    pub fn syllables_over(&self, drawn: &Range<usize>) -> &[Syllable] {
        syllables_over(self.syllables(), drawn)
    }

    /// Every character with a reading, in reading order: what a layout
    /// with pinyin is given.
    ///
    /// Built on the first ask after a text is read, not with the rest of the
    /// index: it costs about three times segmentation, and is asked for only
    /// while tone colours or pinyin are shown.
    pub fn syllables(&self) -> &Arc<[Syllable]> {
        self.syllables.get_or_init(|| {
            self.focusable
                .chunk_by(|word, next| word.end == next.start)
                .flat_map(|words| self.syllables_in(words))
                .collect()
        })
    }

    /// The words a focus may rest on, in reading order.
    pub fn focusable(&self) -> &[Range<usize>] {
        &self.focusable
    }

    /// Which focusable word covers `byte`, for a jump that must land on a
    /// word rather than at a byte the focus cannot rest on.
    ///
    /// A binary search, the spans being in reading order: a chapter holds
    /// tens of thousands of them and a jump asks this of each one.
    pub fn word_at(&self, byte: usize) -> Option<usize> {
        let at = self.focusable.partition_point(|span| span.end <= byte);
        (at < self.focusable.len()).then_some(at)
    }

    /// Whether `span` is a word rather than punctuation or a space.
    ///
    /// One rule rather than one per caller: a focus rests on these, and a
    /// voice is followed through them, so the two must agree about what a
    /// word is or a highlight could land where a focus can never go.
    pub fn is_word(&self, span: &Range<usize>) -> bool {
        crate::common::words::is_word(self.word(span))
    }

    /// The last sentence holding a word, which is where a step back
    /// from the chapter after arrives.
    pub fn last_worded_sentence(&self) -> Option<usize> {
        self.document.sentence_at(self.focusable.last()?.start)
    }

    /// Where a sentence sits in the text.
    pub fn sentence_span(&self, index: usize) -> Option<Range<usize>> {
        Some(self.document.sentences().get(index)?.span())
    }

    /// The text of `span`, as it reads.
    ///
    /// A focus may rest on any span the segmenter found that holds a
    /// letter or a character, which is every one that is not punctuation
    /// or a space; an unknown character stays reachable, since showing
    /// that the dictionary lacks it beats being unable to ask.
    pub fn word(&self, span: &Range<usize>) -> &str {
        &self.document.text()[span.start..span.end]
    }

    /// Every sentence of the text, as it reads. What a voice is handed one
    /// at a time, and what anything walking the whole text counts.
    pub fn sentences(&self) -> impl Iterator<Item = &str> {
        self.document
            .sentences()
            .iter()
            .map(|sentence| self.word(&sentence.span()))
    }

    /// The dictionary every word is answered from.
    pub fn reader(&self) -> &Reader {
        &self.reader
    }

    /// The text as it was given, which every span indexes into.
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// The words and the blocks they sit in, which is what a layout is
    /// given.
    ///
    /// The words tile the text in reading order - the segmenter gives them
    /// up a sentence at a time and a layout wants them as one run - and
    /// the blocks are what places a heading apart from the paragraph under
    /// it, and what places a block that holds no words at all.
    pub fn laid(&self) -> Laid<'_> {
        Laid {
            words: self.words.as_slice(),
            blocks: self.document.blocks(),
            syllables: None,
        }
    }
}

/// `numbered` in `tone`, where that is not its own: `bu4` said rising is
/// `bu2`.
fn retoned(numbered: &str, tone: Option<u8>) -> Cow<'_, str> {
    match tone {
        Some(tone) if syllable_tone(numbered) != Some(tone) => {
            Cow::Owned(format!("{}{tone}", &numbered[..numbered.len() - 1]))
        }
        _ => Cow::Borrowed(numbered),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::Reading;
    use crate::reader::Reader;
    use crate::ui::test_harness::fixture_reader;

    #[test]
    fn reading_again_replaces_what_came_before() {
        let mut reading = Reading::new(fixture_reader());
        reading.open("你好".to_owned());
        reading.open("世界".to_owned());

        assert_eq!(reading.document().text(), "世界");
    }

    /// 不 and 一 are shown as they are said before the next word, where
    /// nothing stands between, and a third tone before a third as it is
    /// written.
    #[test]
    fn the_page_shows_the_tones_a_textbook_writes() {
        let cedict = "不 不 [bu4] /no/\n是 是 [shi4] /is/\n天 天 [tian1] /day/\n\
            一 一 [yi1] /one/\n你好 你好 [ni3 hao3] /hello/\n";
        let reader = Reader::load(cedict.as_bytes()).expect("the dictionary parses");
        let mut reading = Reading::new(Arc::new(reader));
        reading.open("不是一天，你好不，是".to_owned());

        let shown: Vec<(&str, Option<u8>)> = (reading.syllables().iter())
            .map(|syllable| (&*syllable.pinyin, syllable.tone))
            .collect();
        let expected = [
            ("bú", 2),
            ("shì", 4),
            ("yì", 4),
            ("tiān", 1),
            ("nǐ", 3),
            ("hǎo", 3),
            ("bù", 4),
            ("shì", 4),
        ];
        assert_eq!(shown, expected.map(|(pinyin, tone)| (pinyin, Some(tone))));
        let spans = reading.syllables().iter().map(|syllable| &syllable.span);
        let characters: String = spans
            .map(|span| &reading.document().text()[span.clone()])
            .collect();
        assert_eq!(characters, "不是一天你好不是");
    }
}

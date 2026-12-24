//! Which word is being spoken.
//!
//! A voice that knows how long it held each symbol says where it was, and
//! its clip carries that as marks; a word is then placed by them. The
//! others give no alignment away: the whole sentence is laid into the
//! prompt before a single frame is drawn, so there is no text position to
//! harvest from generation. What is exact is the clip's length, so a word
//! is placed in it by estimate — in proportion to the syllables it is read
//! in.
//!
//! An estimate is better here than it sounds, because synthesis is per
//! sentence: the reckoning starts afresh at every full stop, so an error
//! reaches the end of one sentence rather than accumulating over a page.

use std::ops::Range;
use std::time::Duration;

use crate::reader::{Document, Reader, Sentence};

use crate::common::clip::Mark;
use crate::common::words::is_word;

/// What a mark of punctuation is worth beside a syllable. The voice pauses
/// at one rather than passing over it, and that pause is time the word
/// before it is still being heard.
const PAUSE: f32 = 0.5;

/// The longest word in capitals read letter by letter, as `AI` and `USA`
/// are; a longer one is read as a word.
const SPELLED_OUT: usize = 3;

/// Where each word of one sentence falls in the clip that reads it.
#[derive(Debug)]
pub struct WordTimeline {
    /// The sentence it lays out.
    sentence: Range<usize>,
    /// Each word, and the moment the voice is reckoned to leave it.
    words: Vec<(Range<usize>, Duration)>,
}

impl WordTimeline {
    /// Lays `sentence` out across a clip of `clip` long.
    #[must_use]
    pub fn new(reader: &Reader, document: &Document, sentence: &Sentence, clip: Duration) -> Self {
        let weighed = weigh(reader, document, sentence);
        let total: f32 = weighed.iter().map(|(_, weight)| weight).sum();
        if total <= 0.0 {
            return Self {
                sentence: sentence.span(),
                words: Vec::new(),
            };
        }
        let mut elapsed = 0.0;
        let words = weighed
            .into_iter()
            .map(|(span, weight)| {
                elapsed += weight;
                (span, clip.mul_f32(elapsed / total))
            })
            .collect();
        Self {
            sentence: sentence.span(),
            words,
        }
    }

    /// Lays `sentence` out by where the voice said it was: a word is left
    /// at the first of `marks` at or past where the next word starts, so a
    /// pause is time the word before it is still being heard, and the last
    /// word is left when the clip ends, `clip` in.
    ///
    /// `marks` and `clip` are in the same time, which is the sink's.
    #[must_use]
    pub fn marked(
        document: &Document,
        sentence: &Sentence,
        marks: &[Mark],
        clip: Duration,
    ) -> Self {
        let span = sentence.span();
        let mut spans = sentence
            .words()
            .iter()
            .filter(|word| is_word(&document.text()[word.start..word.end]))
            .peekable();
        let mut words = Vec::new();
        while let Some(word) = spans.next() {
            let leaves = spans
                .peek()
                .and_then(|next| {
                    let next = next.start - span.start;
                    marks.iter().find(|mark| mark.byte as usize >= next)
                })
                .map_or(clip, |mark| Duration::from_millis(mark.millis.into()));
            words.push((word.clone(), leaves));
        }
        Self {
            sentence: span,
            words,
        }
    }

    /// The sentence it lays out.
    #[must_use]
    pub const fn sentence(&self) -> &Range<usize> {
        &self.sentence
    }

    /// The word the voice is reckoned to be in.
    ///
    /// A position past the end keeps the last word rather than losing the
    /// highlight, since a clip may run a little longer than the words in
    /// it are reckoned to.
    #[must_use]
    pub fn word_at(&self, position: Duration) -> Option<Range<usize>> {
        self.words
            .iter()
            .find(|(_, leaves)| position < *leaves)
            .or_else(|| self.words.last())
            .map(|(span, _)| span.clone())
    }

    /// Where the voice is reckoned to reach the word starting at `byte`:
    /// the moment it leaves the word before, or the clip's start for the
    /// first. `None` where no word starts there.
    #[must_use]
    pub fn start_of(&self, byte: usize) -> Option<Duration> {
        let index = self.words.iter().position(|(span, _)| span.start == byte)?;
        Some(
            index
                .checked_sub(1)
                .map_or(Duration::ZERO, |before| self.words[before].1),
        )
    }
}

/// Each word of the sentence with the time it is worth, punctuation folded
/// into the word it follows rather than given a highlight of its own.
fn weigh(reader: &Reader, document: &Document, sentence: &Sentence) -> Vec<(Range<usize>, f32)> {
    let mut weighed: Vec<(Range<usize>, f32)> = Vec::new();
    let mut leading = 0.0;
    for span in sentence.words() {
        let word = &document.text()[span.start..span.end];
        if !is_word(word) {
            match weighed.last_mut() {
                Some((_, weight)) => *weight += PAUSE,
                None => leading += PAUSE,
            }
            continue;
        }
        weighed.push((span.clone(), syllables(reader, word) + leading));
        leading = 0.0;
    }
    weighed
}

/// How many syllables a word is read in: an English word's as it is said,
/// what CC-CEDICT's reading says, or one for each character where it holds
/// none.
fn syllables(reader: &Reader, word: &str) -> f32 {
    if word.chars().all(|letter| letter.is_ascii_alphabetic()) {
        return english_syllables(word) as f32;
    }
    let counted = reader
        .pinyin(word)
        .map_or(0, |pinyin| pinyin.split_whitespace().count());
    if counted == 0 {
        return word.chars().count() as f32;
    }
    counted as f32
}

/// How many syllables an English word is said in: a letter each for a short
/// one in capitals, which is spelled out, and otherwise a run of vowels each,
/// a final silent e not counted.
fn english_syllables(word: &str) -> usize {
    if word.len() <= SPELLED_OUT && word.chars().all(|letter| letter.is_ascii_uppercase()) {
        return word.len();
    }
    let is_vowel = |letter: char| {
        matches!(
            letter.to_ascii_lowercase(),
            'a' | 'e' | 'i' | 'o' | 'u' | 'y'
        )
    };
    let (runs, _) = word.chars().fold((0, false), |(runs, was_vowel), letter| {
        let is = is_vowel(letter);
        (runs + usize::from(is && !was_vowel), is)
    });
    let ending = word.get(word.len().saturating_sub(2)..).unwrap_or(word);
    let is_silent_e =
        ending.ends_with(['e', 'E']) && !ending.eq_ignore_ascii_case("le") && runs > 1;
    (runs - usize::from(is_silent_e)).max(1)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::reader::{Document, Reader};

    use super::{WordTimeline, english_syllables};
    use crate::common::clip::Mark;

    /// The committed fixture dictionary, which holds 今天 and 好.
    fn fixture_reader() -> Reader {
        Reader::load(include_bytes!("../../tests/fixtures/cedict-small.u8"))
            .expect("the fixture dictionary parses")
    }

    fn read(text: &str) -> (Reader, Document) {
        let reader = fixture_reader();
        let document = reader.read(text.to_owned());
        (reader, document)
    }

    fn laid_out(text: &str, clip: Duration) -> WordTimeline {
        let (reader, document) = read(text);
        let sentence = &document.sentences()[0];
        WordTimeline::new(&reader, &document, sentence, clip)
    }

    /// 今天 is two syllables and 好 is one, so the first takes twice the
    /// time of the second, and the full stop is time inside 好 rather than
    /// a highlight of its own.
    #[test]
    fn a_word_takes_time_in_proportion_to_its_syllables() {
        let timeline = laid_out("今天好。", Duration::from_secs(7));

        // Two syllables against one, plus half a syllable of full stop:
        // 4 seconds, then 3.
        assert_eq!(timeline.word_at(Duration::from_secs(1)), Some(0..6));
        assert_eq!(timeline.word_at(Duration::from_millis(3_900)), Some(0..6));
        assert_eq!(timeline.word_at(Duration::from_millis(4_100)), Some(6..9));
        assert_eq!(timeline.word_at(Duration::from_secs(6)), Some(6..9));
    }

    /// A clip may run longer than the words in it are reckoned to, and
    /// losing the highlight at the end would look like a fault.
    #[test]
    fn a_position_past_the_end_keeps_the_last_word() {
        let timeline = laid_out("今天好。", Duration::from_secs(7));

        assert_eq!(timeline.word_at(Duration::from_secs(99)), Some(6..9));
    }

    /// A word starts where the one before it is left, the first at the
    /// clip's start, and a byte inside a word or on punctuation starts
    /// nothing.
    #[test]
    fn a_word_starts_where_the_one_before_is_left() {
        let timeline = laid_out("今天好。", Duration::from_secs(7));

        assert_eq!(timeline.start_of(0), Some(Duration::ZERO));
        let second = timeline.start_of(6).map(|start| start.as_millis());
        assert_eq!(second, Some(4_000));
        assert_eq!(timeline.start_of(3), None);
        assert_eq!(timeline.start_of(9), None);
    }

    fn marked(text: &str, marks: &[(u32, u32)], clip: Duration) -> WordTimeline {
        let (_, document) = read(text);
        let marks: Vec<Mark> = marks
            .iter()
            .map(|&(byte, millis)| Mark { byte, millis })
            .collect();
        WordTimeline::marked(&document, &document.sentences()[0], &marks, clip)
    }

    /// The comma's time is 今天's, 好 is left when the clip ends rather
    /// than at the full stop's mark, and the bytes are the sentence's own
    /// though it is the second of its document.
    #[test]
    fn a_marked_word_is_left_where_the_voice_reached_the_next() {
        let (_, document) = read("好。今天，好。");
        let marks = [(6, 900), (9, 1_300), (12, 1_800), (15, 1_950)]
            .map(|(byte, millis)| Mark { byte, millis });
        let sentence = &document.sentences()[1];

        let timeline = WordTimeline::marked(&document, sentence, &marks, Duration::from_secs(2));

        assert_eq!(timeline.sentence(), &(6..21));
        assert_eq!(timeline.word_at(Duration::from_millis(1_250)), Some(6..12));
        assert_eq!(timeline.word_at(Duration::from_millis(1_350)), Some(15..18));
        assert_eq!(timeline.word_at(Duration::from_millis(1_990)), Some(15..18));
        assert_eq!(timeline.start_of(15), Some(Duration::from_millis(1_300)));
    }

    /// Marks kept when the sentence was cut into other words still place
    /// every word, and a word past the last of them is left with the clip.
    #[test]
    fn marks_made_for_other_words_still_place_every_word() {
        let timeline = marked("今天好。", &[(3, 400), (9, 1_500)], Duration::from_secs(2));
        assert_eq!(timeline.word_at(Duration::from_millis(1_400)), Some(0..6));
        assert_eq!(timeline.word_at(Duration::from_millis(1_600)), Some(6..9));

        let short = marked("今天好。", &[(3, 400)], Duration::from_secs(2));
        assert_eq!(short.word_at(Duration::from_millis(1_900)), Some(0..6));
    }

    #[test]
    fn a_sentence_of_punctuation_alone_places_no_word() {
        let timeline = laid_out("……", Duration::from_secs(1));

        assert_eq!(timeline.word_at(Duration::ZERO), None);
    }

    /// An English word takes the syllables it is said in, not one for each
    /// letter: `Post` is one, so it is left well before `好`'s share.
    #[test]
    fn an_english_word_takes_the_syllables_it_is_said_in() {
        let timeline = laid_out("Post好。", Duration::from_secs(5));

        // One syllable against one and a half: 2 seconds, then 3.
        assert_eq!(timeline.word_at(Duration::from_millis(1_900)), Some(0..4));
        assert_eq!(timeline.word_at(Duration::from_millis(2_100)), Some(4..7));
    }

    #[test]
    fn english_is_counted_by_its_vowels_and_a_short_capital_by_its_letters() {
        let counted: Vec<usize> = [
            "National", "Post", "Online", "Controls", "table", "AI", "NEXCOL",
        ]
        .into_iter()
        .map(english_syllables)
        .collect();

        assert_eq!(counted, [3, 1, 2, 2, 2, 2, 2]);
    }
}

//! What one pass carries, and what it may cost.
//!
//! A batch is padded to its longest row and every row is stepped until the
//! last one ends, so a pass costs its width times its longest sentence
//! rather than the sum of what its sentences would cost apart. This is
//! where that arithmetic lives, apart from the thread that runs it: it
//! names no backend and holds no state.
//!
//! Both models are asked for a batch the same way and neither is asked for
//! one while the other is answering, so what a request is is one type with
//! a case per kind rather than two channels.

/// What one pass is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Batch {
    /// Sentences to read aloud.
    Speak(Vec<String>),
    /// Sentences to translate.
    Translate(Vec<String>),
    /// Sentences whose English is wanted anew: drawn rather than chosen, so
    /// that it can come out another way than the first.
    Retranslate(Vec<String>),
}

impl Batch {
    /// The sentences it owes an answer for, which is what a caller waits
    /// on and what names each reply.
    #[must_use]
    pub const fn sentences(&self) -> &[String] {
        match self {
            Self::Speak(sentences) | Self::Translate(sentences) | Self::Retranslate(sentences) => {
                sentences.as_slice()
            }
        }
    }

    /// Whether it asks for nothing.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.sentences().is_empty()
    }

    /// The same batch cut to what one pass of its kind may carry.
    ///
    /// Done on the way in, so the rule holds wherever the batch was
    /// composed rather than being one the caller is trusted to have
    /// applied.
    #[must_use]
    pub fn trimmed(mut self, rows: usize) -> Self {
        match &mut self {
            Self::Speak(sentences) => sentences.truncate(affordable(sentences, rows)),
            Self::Translate(sentences) | Self::Retranslate(sentences) => {
                sentences.truncate(translatable(sentences, rows));
            }
        }
        self
    }
}

/// What one pass may cost, counted in rows times the characters of its
/// longest sentence.
///
/// Eight sentences of a dozen characters is what the width was chosen for
/// and stays one pass; eight of a hundred and thirty exhausted an 8GB card,
/// and becomes several.
///
/// Measured on an RTX 5070 Laptop against a page of four 130-character
/// sentences: 520 peaked at 7679MB of the card's 8151 and 260 at 6975, for
/// a page that took half again as long. The larger of the two left 470MB,
/// which is less than a desktop compositor can be holding, so the margin is
/// worth more than the throughput — and only a page of unusually long
/// sentences pays for it, since sentences up to 32 characters still go
/// eight at a time.
const BATCH_BUDGET: usize = 260;

/// What one translation pass may cost, counted the same way: rows times
/// the characters of its longest row.
///
/// Measured on an RTX 5070 Laptop with the voice put down, which is how
/// the thread holds it: a page of eight rows of some fifty characters ran
/// well inside the card, and the answer a row draws is bounded by its own
/// sentence rather than by the batch. What the number is for is the same
/// as the voice's - a chapter of long paragraphs must not be asked for in
/// one pass - and it is larger because a translation's positions are
/// tokens of text rather than frames of audio.
const TRANSLATE_BUDGET: usize = 900;

/// How many of `sentences`, in the order given, one pass may carry.
///
/// Never none: a sentence longer than the whole budget is spoken by itself,
/// since refusing it would leave it unspoken for good.
#[must_use]
pub fn affordable(sentences: &[String], rows: usize) -> usize {
    fitting(sentences, rows, BATCH_BUDGET)
}

/// The same, for a batch of translations.
#[must_use]
pub fn translatable(sentences: &[String], rows: usize) -> usize {
    fitting(sentences, rows, TRANSLATE_BUDGET)
}

/// How many of `sentences` one pass may carry.
///
/// One rule for both models, because both pad a batch to its longest row
/// and step every row until the last one ends: what a pass costs is its
/// width times its longest row, whichever is answering.
fn fitting(sentences: &[String], rows: usize, budget: usize) -> usize {
    let mut longest = 0;
    let mut fitted = 0;

    for length in sentences
        .iter()
        .take(rows)
        .map(|sentence| sentence.chars().count())
    {
        longest = longest.max(length);
        if fitted > 0 && (fitted + 1) * longest > budget {
            break;
        }
        fitted += 1;
    }

    fitted
}

/// The characters in the longest of them, which is what every row of a
/// padded batch costs and so what every budget here is measured against.
#[must_use]
pub fn longest_row(sentences: &[&str]) -> usize {
    sentences
        .iter()
        .map(|sentence| sentence.chars().count())
        .max()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{BATCH_BUDGET, Batch, TRANSLATE_BUDGET, affordable, translatable};

    /// A page of the shape that exhausted an 8GB card: a few sentences of
    /// some 130 characters among the short ones a text also holds.
    fn long_page() -> Vec<String> {
        let mut page: Vec<String> = std::iter::repeat_n("字".repeat(130), 4).collect();
        page.extend(std::iter::repeat_n("今天天氣很好。".to_owned(), 4));
        page
    }

    /// Eight short sentences is what the width was chosen for, and the
    /// budget must not take that away.
    #[test]
    fn a_page_of_short_sentences_still_goes_in_one_pass() {
        let short: Vec<String> = std::iter::repeat_n("今天天氣很好。".to_owned(), 8).collect();

        assert_eq!(affordable(&short, 8), 8);
    }

    /// A pass costs its width times its longest row, so the sentences that
    /// exhausted the card go several at a time rather than eight.
    #[test]
    fn a_pass_stops_at_what_it_can_afford() {
        let long = long_page();

        let rows = affordable(&long, long.len());

        assert!(rows > 0 && rows < long.len(), "{rows} of {}", long.len());
        let longest = long[..rows]
            .iter()
            .map(|sentence| sentence.chars().count())
            .max()
            .expect("a row");
        assert!(rows * longest <= BATCH_BUDGET, "{rows} rows of {longest}");
    }

    /// Refusing a sentence no budget can hold would leave it unspoken for
    /// good, so it is spoken by itself instead.
    #[test]
    fn a_sentence_past_the_whole_budget_is_still_asked_for() {
        let huge = "字".repeat(BATCH_BUDGET * 2);

        assert_eq!(affordable(&[huge, "好。".to_owned()], 8), 1);
    }

    /// The row cap a reader set is still a cap.
    #[test]
    fn no_pass_carries_more_rows_than_were_asked_for() {
        let short: Vec<String> = std::iter::repeat_n("好。".to_owned(), 8).collect();

        assert_eq!(affordable(&short, 3), 3);
    }

    /// A page of translations is what a chapter is worked in, and the
    /// budget must not take the width away from short sentences.
    #[test]
    fn a_page_of_short_sentences_translates_in_one_pass() {
        let short: Vec<String> = std::iter::repeat_n("今天天氣很好。".to_owned(), 8).collect();

        assert_eq!(translatable(&short, 8), 8);
    }

    /// A row no budget can hold is asked for by itself, since refusing it
    /// would leave it untranslated for good.
    #[test]
    fn a_sentence_past_the_whole_translation_budget_is_still_asked_for() {
        let huge = "字".repeat(TRANSLATE_BUDGET * 2);

        assert_eq!(translatable(&[huge, "好。".to_owned()], 8), 1);
    }

    /// What reaches the thread is cut by the rule of its own kind, whichever
    /// that is.
    #[test]
    fn a_batch_is_trimmed_by_the_budget_of_its_kind() {
        let long = long_page();
        let trimmed = Batch::Speak(long.clone()).trimmed(long.len());
        assert_eq!(
            trimmed.sentences().len(),
            affordable(&long, long.len()),
            "{trimmed:?}"
        );

        // Rows the two rules cut apart: all four fit the translation budget,
        // and two the speaking one.
        let asked: Vec<String> = std::iter::repeat_n("字".repeat(100), 4).collect();
        let kept = translatable(&asked, asked.len());
        assert_ne!(kept, affordable(&asked, asked.len()));
        let trimmed = Batch::Translate(asked).trimmed(4);
        assert_eq!(trimmed.sentences().len(), kept, "{trimmed:?}");
    }
}

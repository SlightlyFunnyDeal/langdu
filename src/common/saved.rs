//! The words a reader saved, and the file they are kept as.
//!
//! A word is saved once: it keeps the sentence it was first saved from and
//! the place that was, and saving it again takes it off the list. What it
//! means is not kept - a card asks the dictionaries each time, so one added
//! later answers for a word saved before it.

pub mod anki;

use super::naming::chapter_beside;

/// What stands between the fields of a line, and what a field may
/// therefore not hold.
const SEPARATOR: &str = "\t";

/// What stands between a book and a chapter in where a word was met.
const SOURCE_SEPARATOR: &str = " · ";

/// One saved word, and where it was met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedWord {
    /// The word as the page wrote it.
    pub word: String,
    /// The sentence it was saved from.
    pub sentence: String,
    /// The book's title.
    pub book: String,
    /// The chapter's name.
    pub chapter: String,
    /// The file or page the book was opened from, or a pasted text's kept
    /// copy; empty for a paste nothing kept.
    pub origin: String,
    /// Which chapter, counted from zero.
    pub chapter_index: usize,
    /// Which byte of the chapter the word starts at.
    pub offset: usize,
    /// When it was saved, in seconds since the Unix epoch.
    pub saved_at: u64,
}

impl SavedWord {
    /// Where it was met: the book and the chapter, whichever it has, and
    /// once where they are called the same, as an article's are.
    #[must_use]
    pub fn source(&self) -> String {
        [
            self.book.as_str(),
            chapter_beside(&self.book, &self.chapter),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(SOURCE_SEPARATOR)
    }
}

/// Every saved word, in the order they were saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    saved: Vec<SavedWord>,
    /// Lines of the file that are no saved word here, written back as they
    /// were: another version's, or a reader's own.
    unread: Vec<String>,
}

impl Words {
    /// Whether `word` is saved.
    #[must_use]
    pub fn holds(&self, word: &str) -> bool {
        self.saved.iter().any(|saved| saved.word == word)
    }

    /// Saves `saved`, or takes its word off the list where it is on it
    /// already; says whether the word is now saved.
    pub fn toggle(&mut self, saved: SavedWord) -> bool {
        if self.remove(&saved.word) {
            return false;
        }
        self.saved.push(saved);
        true
    }

    /// Takes `word` off the list, and says whether it was on it.
    pub fn remove(&mut self, word: &str) -> bool {
        let at = self.saved.iter().position(|saved| saved.word == word);
        at.map(|at| self.saved.remove(at)).is_some()
    }

    /// Adds the words of `others` that are not on the list, after those that
    /// are, answering how many.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn take_in(&mut self, others: Self) -> usize {
        let had = self.saved.len();
        for word in others.saved {
            if !self.holds(&word.word) {
                self.saved.push(word);
            }
        }
        self.saved.len() - had
    }

    /// The words, oldest first.
    #[must_use]
    pub fn saved(&self) -> &[SavedWord] {
        &self.saved
    }

    /// The list a file holds. A line that is no saved word is kept as it
    /// is and written back, so a list from another version, or one edited
    /// by hand, loses nothing by being saved to.
    #[must_use]
    pub fn parsed(text: &str) -> Self {
        let mut words = Self::default();
        for line in text.lines().filter(|line| !line.is_empty()) {
            match parsed_line(line) {
                Some(saved) => words.saved.push(saved),
                None => words.unread.push(line.to_owned()),
            }
        }
        words
    }

    /// The file the list is kept as: a line a word, its fields
    /// tab-separated, then the lines that were not read.
    #[must_use]
    pub fn rendered(&self) -> String {
        let saved = self.saved.iter().map(rendered_line);
        let unread = self.unread.iter().map(|line| format!("{line}\n"));
        saved.chain(unread).collect()
    }
}

fn parsed_line(line: &str) -> Option<SavedWord> {
    let fields: Vec<&str> = line.split(SEPARATOR).collect();
    let [
        word,
        sentence,
        book,
        chapter,
        origin,
        index,
        offset,
        saved_at,
    ] = fields[..]
    else {
        return None;
    };
    Some(SavedWord {
        word: word.to_owned(),
        sentence: sentence.to_owned(),
        book: book.to_owned(),
        chapter: chapter.to_owned(),
        origin: origin.to_owned(),
        chapter_index: index.parse().ok()?,
        offset: offset.parse().ok()?,
        saved_at: saved_at.parse().ok()?,
    })
}

fn rendered_line(saved: &SavedWord) -> String {
    let fields = [
        on_one_line(&saved.word),
        on_one_line(&saved.sentence),
        on_one_line(&saved.book),
        on_one_line(&saved.chapter),
        on_one_line(&saved.origin),
        saved.chapter_index.to_string(),
        saved.offset.to_string(),
        saved.saved_at.to_string(),
    ];
    format!("{}\n", fields.join(SEPARATOR))
}

/// A field with nothing in it that would end the field or the line.
fn on_one_line(field: &str) -> String {
    field.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests;

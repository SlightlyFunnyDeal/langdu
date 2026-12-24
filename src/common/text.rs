//! A text that arrived as itself, as a book.
//!
//! A pasted text and a plain file are books of one chapter above the
//! frontend, so nothing holding a book has to ask where its text came
//! from. What such a text is in is stated rather than left open: this is a
//! Chinese reader read by a Mandarin voice, and a book saved from one has
//! to say what language it is in - the format leaves no room to say
//! nothing, and an empty answer is a book a conforming reader may decline.

use crate::reader::{Book, Chapter};

/// What a text arriving with nothing said about it is taken to be.
pub const LANGUAGE: &str = "zh-Hant";

/// `text` as a book of one chapter, called `title` where it has one.
#[must_use]
pub fn as_book(title: String, text: String) -> Book {
    Book {
        title,
        language: Some(LANGUAGE.to_owned()),
        chapters: vec![Chapter::from_text(text)],
        ..Book::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{LANGUAGE, as_book};

    /// A book saved from a pasted text has to state a language, so what a
    /// bare text is taken to be is answered here rather than left empty.
    #[test]
    fn a_bare_text_is_a_book_of_one_chapter_that_says_what_it_is_in() {
        let book = as_book(String::new(), "今天好。".to_owned());

        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].text, "今天好。");
        assert_eq!(book.language.as_deref(), Some(LANGUAGE));
        assert_eq!(book.title, "");
    }

    #[test]
    fn a_text_read_from_a_file_keeps_the_name_it_was_given() {
        assert_eq!(as_book("聊齋".to_owned(), String::new()).title, "聊齋");
    }
}

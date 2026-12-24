//! What counts as a word.
//!
//! A focus may rest on a span the segmenter found only if it holds a
//! letter or a character; punctuation and spaces are neither, and an arrow
//! landing on one would be a focus the dictionary can say nothing about.
//! The same question decides what a word timeline weighs, and both
//! frontends ask it, so it is answered once here rather than spelled
//! `is_alphanumeric` in one place and as a character class in another.

/// Whether `word` is something a reader may rest on and look up.
#[must_use]
pub fn is_word(word: &str) -> bool {
    word.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::is_word;

    #[test]
    fn punctuation_and_spaces_are_not_words() {
        assert!(is_word("今天"));
        assert!(is_word("hello"));
        assert!(is_word("42"));
        assert!(!is_word("。"));
        assert!(!is_word("，"));
        assert!(!is_word(" "));
        assert!(!is_word(""));
    }
}

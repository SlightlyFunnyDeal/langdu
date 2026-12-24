//! Reading a book's own translation back out of it.
//!
//! The inverse of what an export writes: each chapter names a file of its
//! sentences' English, and a book carrying one can fill a reader's cache
//! rather than being translated again. What is handed over is the sentence
//! as the flattener reads it - the same string the export was asked about,
//! and so the same key.
//!
//! The caller is asked whether it wants a sentence before that sentence's
//! English is handed over, the way it is for a clip; the file is small
//! enough that it is read whole either way, where a book's clips are
//! gigabytes.
//!
//! What the book says is followed rather than assumed: a key resolves
//! through the chapter's own anchors to a byte, and the sentence is
//! whichever one that byte falls in. A key it cannot honour is counted
//! rather than guessed at.

use rbook::Epub;
use rbook::epub::spine::EpubSpineEntry;

use crate::epub::export::TRANSLATION_PROPERTY;
use crate::epub::narration::Imported;
use crate::epub::resolve::Resolved;
use crate::epub::sidecar;

/// One sentence, and what a book says it says in English.
#[derive(Debug)]
pub struct Translated {
    /// The sentence as the chapter reads, which is what a cache keys by.
    pub sentence: String,
    /// What the book carries as its English.
    pub english: String,
}

/// The walk itself, over an archive somebody else opened.
pub(crate) fn walk(
    epub: &Epub,
    mut wants: impl FnMut(&str) -> bool,
    mut takes: impl FnMut(Translated),
) -> Imported {
    let mut found = Imported::default();

    for spine in epub.spine().iter().filter(EpubSpineEntry::is_linear) {
        let Some(chapter) = spine.manifest_entry() else {
            continue;
        };
        let Some(named) = chapter
            .refinements()
            .by_property(TRANSLATION_PROPERTY)
            .next()
        else {
            continue;
        };
        let Some(englished) = epub
            .manifest()
            .by_id(named.value())
            .and_then(|entry| entry.read_bytes().ok())
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|json| sidecar::read(&json))
        else {
            found.skipped += 1;
            continue;
        };
        let Ok(xhtml) = chapter.read_str() else {
            continue;
        };
        let resolved = Resolved::of(&xhtml);

        for pair in englished {
            let Some((id, english)) = pair else {
                found.skipped += 1;
                continue;
            };
            let Some(sentence) = resolved.sentence(&id) else {
                found.skipped += 1;
                continue;
            };
            if !wants(sentence) {
                continue;
            }
            found.paired += 1;
            takes(Translated {
                sentence: sentence.to_owned(),
                english,
            });
        }
    }

    found
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use crate::epub::archive::Opened;

    use super::Translated;
    use crate::epub::test_epub::TestBook;

    const CHAPTER: &str = "text/ch1.xhtml";
    const SIDECAR: &str = "translation/ch1.json";

    /// A chapter of two sentences with English for both.
    fn translated() -> TestBook {
        with(r#"{"s1":"The first.","s2":"The second."}"#)
    }

    /// The same book, saying its translation however the argument says.
    fn with(json: &str) -> TestBook {
        TestBook::new("譯本")
            .chapter(
                CHAPTER,
                "<p><span id=\"s1\">第一句。</span><span id=\"s2\">第二句。</span></p>",
            )
            .translation(CHAPTER, SIDECAR, json)
    }

    /// Everything the book carries, wanted.
    fn read(book: &TestBook) -> (Vec<Translated>, usize) {
        wanting(book, |_| true)
    }

    /// The same, where only what `wants` says is asked for.
    fn wanting(book: &TestBook, wants: impl FnMut(&str) -> bool) -> (Vec<Translated>, usize) {
        let mut taken = Vec::new();
        let found = Opened::read(Cursor::new(book.bytes()))
            .expect("the book opens")
            .translation(wants, |one| taken.push(one));
        assert_eq!(found.paired, taken.len(), "what it counted is what it gave");
        (taken, found.skipped)
    }

    /// The whole point: each key comes back as the sentence the chapter
    /// reads and the English the book carries for it.
    #[test]
    fn each_key_comes_back_as_its_sentence_and_its_english() {
        let (taken, skipped) = read(&translated());

        assert_eq!(skipped, 0);
        let said: Vec<(&str, &str)> = taken
            .iter()
            .map(|one| (one.sentence.as_str(), one.english.as_str()))
            .collect();
        assert_eq!(
            said,
            [("第一句。", "The first."), ("第二句。", "The second.")]
        );
    }

    /// A sentence is whichever one the key's byte falls in, so a file
    /// numbering its own way reads as well as this module's.
    #[test]
    fn a_key_names_the_sentence_its_byte_falls_in() {
        let book = TestBook::new("別的號碼")
            .chapter(
                CHAPTER,
                "<p>第一句。<span id=\"anything\">第二句。</span></p>",
            )
            .translation(CHAPTER, SIDECAR, r#"{"anything":"The second."}"#);

        let (taken, skipped) = read(&book);

        assert_eq!(skipped, 0);
        assert_eq!(taken[0].sentence, "第二句。");
    }

    #[test]
    fn a_key_landing_in_no_text_is_skipped() {
        let (taken, skipped) = read(&with(r#"{"nowhere":"Nothing."}"#));

        assert_eq!((taken.len(), skipped), (0, 1));
    }

    /// A book may carry a file of any shape under this name, and one
    /// whose values are not English is not English.
    #[test]
    fn a_value_that_is_not_a_string_is_skipped() {
        let (taken, skipped) = read(&with(r#"{"s1":42,"s2":"The second."}"#));

        assert_eq!(skipped, 1);
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].english, "The second.");
    }

    /// A chapter naming a translation this cannot read is a claim the
    /// book made and could not keep, which is counted rather than
    /// silently absent.
    #[test]
    fn a_file_that_will_not_parse_is_skipped() {
        let (taken, skipped) = read(&with("[1, 2, 3]"));

        assert_eq!((taken.len(), skipped), (0, 1));
    }

    /// A book with no English in it is not a failure, which is what lets
    /// the reader ask this of every book it opens.
    #[test]
    fn a_book_carrying_no_translation_pairs_nothing() {
        let book = TestBook::new("無譯").chapter(CHAPTER, "<p>一句話。</p>");

        let (taken, skipped) = read(&book);

        assert_eq!((taken.len(), skipped), (0, 0));
    }

    #[test]
    fn a_sentence_nobody_wants_is_not_handed_over() {
        let (taken, skipped) = wanting(&translated(), |sentence| sentence == "第二句。");

        assert_eq!(skipped, 0, "passing one over is not a pair refused");
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].sentence, "第二句。");
    }
}

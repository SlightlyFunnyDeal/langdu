//! Reading a book off disk, for checking the flattener against what real
//! conversion tools emit.
//!
//! Ignored, because it needs a file this repository does not carry. Run it
//! with the path to one:
//!
//! ```text
//! LANGDU_EPUB=~/books/novel.epub cargo test epub::tests::real_book:: -- --ignored --nocapture
//! ```

use std::io::Cursor;

use crate::epub::{Opened, read_book};

use crate::reader::{BlockKind, Book};

/// Where to find the book.
const BOOK_PATH: &str = "LANGDU_EPUB";

/// How much of a chapter to show.
const PREVIEW: usize = 60;

#[test]
#[ignore = "needs an EPUB named by LANGDU_EPUB"]
fn a_real_book_reads_into_chapters_that_hold_together() {
    let path = std::env::var(BOOK_PATH)
        .unwrap_or_else(|_| panic!("set {BOOK_PATH} to the path of an EPUB"));
    let bytes = std::fs::read(&path).unwrap_or_else(|why| panic!("reading {path}: {why}"));

    let book = read_book(Cursor::new(bytes)).expect("the book reads");

    describe(&book);
    holds_together(&book);
}

fn describe(book: &Book) {
    println!(
        "{} [{}] {:?}, {} chapters, {} contents, {} pictures",
        book.title,
        book.language.as_deref().unwrap_or("no language"),
        book.direction,
        book.chapters.len(),
        book.contents.len(),
        book.images.len(),
    );
    for (index, chapter) in book.chapters.iter().enumerate() {
        let opening: String = chapter.text.chars().take(PREVIEW).collect();
        println!(
            "  {index}. {} {} blocks, {} characters: {opening}",
            chapter.title.as_deref().unwrap_or("untitled"),
            chapter.blocks.len(),
            chapter.text.chars().count(),
        );
    }
    for entry in &book.contents {
        println!(
            "  {:indent$}{} -> {}:{}",
            "",
            entry.label,
            entry.chapter,
            entry.offset,
            indent = entry.depth * 2,
        );
    }
}

/// Every claim the model makes about a book it read, checked against the
/// book it actually read.
fn holds_together(book: &Book) {
    assert!(!book.chapters.is_empty(), "a book with no chapter");

    for chapter in &book.chapters {
        let mut previous = 0;
        for block in &chapter.blocks {
            assert!(block.span.start >= previous, "blocks are out of order");
            assert!(
                chapter.text.get(block.span.clone()).is_some(),
                "a block does not lie on a character boundary of its chapter"
            );
            assert_eq!(
                block.span.is_empty(),
                matches!(block.kind, BlockKind::Rule | BlockKind::Image { .. }),
                "a block holds text it should not, or holds none it should"
            );
            previous = block.span.end;
        }
    }

    for entry in &book.contents {
        let chapter = book
            .chapters
            .get(entry.chapter)
            .expect("a contents entry points at a chapter that is there");
        assert!(
            chapter.text.is_char_boundary(entry.offset),
            "{} points into the middle of a character",
            entry.label
        );
    }

    for image in &book.images {
        assert!(
            book.chapters.iter().any(|chapter| {
                chapter.blocks.iter().any(|block| {
                    matches!(&block.kind, BlockKind::Image { href, .. } if *href == image.href)
                })
            }),
            "{} is carried but no block names it",
            image.href
        );
    }
}

/// The export's round trip against a real conversion, which the in-memory
/// fixtures cannot stand for: their markup is ours, and a community book's
/// is whatever a converter emitted.
///
/// Nothing is narrated, so what this checks is the text half alone - every
/// chapter's words and layout surviving being written out and read back.
#[test]
#[ignore = "needs an EPUB named by LANGDU_EPUB"]
fn a_real_book_survives_being_written_out_and_read_back() {
    let path = std::env::var(BOOK_PATH)
        .unwrap_or_else(|_| panic!("set {BOOK_PATH} to the path of an EPUB"));
    let bytes = std::fs::read(&path).unwrap_or_else(|why| panic!("reading {path}: {why}"));
    let before = read_book(Cursor::new(bytes)).expect("the book reads");

    let mut archive = Vec::new();
    let carried = crate::epub::write_book(
        before.clone(),
        &super::support::credits(),
        |_: &str| None,
        &mut archive,
    )
    .expect("the book is written");
    let after = read_book(Cursor::new(archive)).expect("the book reads back");

    println!(
        "{} chapters, {} sentences, {} narrated",
        after.chapters.len(),
        carried.sentences,
        carried.narrated
    );

    super::support::assert_same_layout(&before, &after);
}

/// The round trip against a real conversion rather than markup of our
/// own: every sentence of a real book answered for, written out, and its
/// narration read back. What comes back has to be the sentences that went
/// in, because those strings are what a cache finds a clip by - and a real
/// book is where the ragged shapes are, one chapter in a single element
/// among them.
#[test]
#[ignore = "needs an EPUB named by LANGDU_EPUB"]
fn a_real_book_hands_back_the_sentences_it_was_asked_about() {
    let path = std::env::var(BOOK_PATH)
        .unwrap_or_else(|_| panic!("set {BOOK_PATH} to the path of an EPUB"));
    let file = std::fs::File::open(&path).unwrap_or_else(|why| panic!("reading {path}: {why}"));
    let before = read_book(file).expect("the book reads");

    let mut asked = Vec::new();
    let archive = super::support::exported(&before, |sentence| {
        asked.push(sentence.to_owned());
        Some(super::support::every_sentence(sentence))
    });

    let mut heard = Vec::new();
    let found = Opened::read(Cursor::new(archive))
        .expect("the book opens")
        .narration(|_| true, |one| heard.push(one.sentence));

    println!("{} asked about, {} paired back", asked.len(), found.paired);
    assert_eq!(found.skipped, 0, "pairs this module wrote it cannot read");
    assert_eq!(heard, asked, "what was asked about is what came back");
}

//! What the export and narration tests both build on: a book in hand, a
//! stand-in clip, and the archive written from them.
//!
//! Shared because the two halves check one round trip from either end -
//! what is written, and what reading it back gives - and a fixture that
//! differed between them would prove less than it appears to.

use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use crate::epub::{Answers, AudioSource, Credits, Narration, Narrator, write_book};
use crate::reader::{Block, BlockKind, Book, Chapter};

/// Stands in for a clip. The module stores what it is given without
/// reading it, so what a real one holds is beside the point here.
pub const CLIP: &[u8] = b"a clip, as far as this module is concerned";

/// What a caller says its clips are, which is the only thing the archive
/// records about them.
pub const CLIP_TYPE: &str = "audio/ogg; codecs=opus";

/// What such a clip's file is called.
pub const CLIP_NAME: &str = "opus";

/// What the tests' books say translated them, where anything did.
pub const TRANSLATOR: &str = "qwen3-0.6b";

pub fn narrator() -> Narrator {
    Narrator {
        speaker: "vivian".to_owned(),
        checkpoint: "qwen3-tts-0.6b".to_owned(),
    }
}

/// Both credits, the translator always named - so that a book with no
/// English is one that names none because nothing was translated rather
/// than because nothing could have been.
pub fn credits() -> Credits {
    Credits {
        narrator: narrator(),
        translator: Some(TRANSLATOR.to_owned()),
    }
}

/// A caller with both answers, for what a closure alone cannot say.
pub struct Both<N, T>(pub N, pub T);

impl<N, T> Answers for Both<N, T>
where
    N: FnMut(&str) -> Option<Narration>,
    T: FnMut(&str) -> Option<String>,
{
    fn narration(&mut self, sentence: &str) -> Option<Narration> {
        (self.0)(sentence)
    }

    fn translation(&mut self, sentence: &str) -> Option<String> {
        (self.1)(sentence)
    }
}

/// What a sentence is said to say in English, which nothing here reads:
/// the claim is that what went in comes back, not that it is a
/// translation.
pub fn english_of(sentence: &str) -> String {
    format!("english of {} characters", sentence.chars().count())
}

pub fn chapter(title: &str, text: &str) -> Chapter {
    Chapter {
        title: Some(title.to_owned()),
        blocks: vec![Block::paragraph(0..text.len())],
        text: text.to_owned(),
    }
}

pub fn book(chapters: Vec<Chapter>) -> Book {
    Book {
        title: "測試書".to_owned(),
        language: Some("zh-TW".to_owned()),
        chapters,
        ..Book::default()
    }
}

/// Answers for every sentence, naming each clip by its own words so that
/// the same sentence twice is the same file.
pub fn every_sentence(sentence: &str) -> Narration {
    Narration {
        name: format!(
            "{:016x}.{CLIP_NAME}",
            sentence.len() as u64 * 31 + u64::from(sentence.as_bytes()[0])
        ),
        media_type: CLIP_TYPE.to_owned(),
        audio: AudioSource::Memory(CLIP.to_vec()),
        duration: Duration::from_secs_f32(1.5),
    }
}

/// Which archive entries are files of the kind `extension` names.
pub fn entries_ending_in(archive: &[u8], extension: &str) -> Vec<String> {
    let zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).expect("an archive");
    zip.file_names()
        .map(|name| name.expect("a readable name").into_owned())
        .filter(|name| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        })
        .collect()
}

pub fn exported(book: &Book, narration: impl FnMut(&str) -> Option<Narration>) -> Vec<u8> {
    exported_by(book, narration)
}

/// The same, for a caller that answers both questions.
pub fn exported_by(book: &Book, answers: impl Answers) -> Vec<u8> {
    let mut bytes = Vec::new();
    write_book(book.clone(), &credits(), answers, &mut bytes).expect("the book is written");
    bytes
}

/// The book with every sentence answered for, which is a book read all the
/// way through.
pub fn narrated(book: &Book) -> Vec<u8> {
    exported(book, |sentence| Some(every_sentence(sentence)))
}

/// The same, read and translated all the way through.
pub fn narrated_and_translated(book: &Book) -> Vec<u8> {
    exported_by(
        book,
        Both(
            |sentence: &str| Some(every_sentence(sentence)),
            |sentence: &str| Some(english_of(sentence)),
        ),
    )
}

/// Reads one file out of the archive, which is how the overlay and the
/// package are checked without going back through the reader.
pub fn file_in(archive: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).expect("an archive");
    let mut found = String::new();
    zip.by_name(name)
        .expect(name)
        .read_to_string(&mut found)
        .expect("readable");
    found
}

/// The archive on disk, since reading a book's narration is what a file
/// rather than a buffer is for.
pub fn saved(name: &str, archive: &[u8]) -> PathBuf {
    let at = std::env::temp_dir().join(format!("langdu-{}-{name}.epub", std::process::id()));
    std::fs::write(&at, archive).expect("the file is writable");
    at
}

/// That `after` lays out as `before` does: each chapter's text and blocks,
/// with a picture block compared by what it shows - its `alt`, and the bytes
/// its own book carries under its `href` - since the export keeps every
/// picture under a path of its own rather than the one the book used.
pub fn assert_same_layout(before: &Book, after: &Book) {
    assert_eq!(after.chapters.len(), before.chapters.len(), "chapters");
    assert_eq!(after.images.len(), before.images.len(), "pictures");
    for (index, (got, want)) in after.chapters.iter().zip(&before.chapters).enumerate() {
        assert_eq!(got.text, want.text, "chapter {index} text");
        assert_eq!(
            got.blocks.len(),
            want.blocks.len(),
            "chapter {index} blocks"
        );
        for (block, (found, expected)) in got.blocks.iter().zip(&want.blocks).enumerate() {
            assert_eq!(
                found.span, expected.span,
                "chapter {index} block {block} span"
            );
            match (&found.kind, &expected.kind) {
                (
                    BlockKind::Image { href, alt },
                    BlockKind::Image {
                        href: expected_href,
                        alt: expected_alt,
                    },
                ) => {
                    assert_eq!(alt, expected_alt, "chapter {index} block {block} alt");
                    assert_eq!(
                        bytes_named(after, href),
                        bytes_named(before, expected_href),
                        "chapter {index} block {block} picture"
                    );
                }
                (kind, expected) => assert_eq!(kind, expected, "chapter {index} block {block}"),
            }
        }
    }
}

fn bytes_named<'a>(book: &'a Book, href: &str) -> Option<&'a [u8]> {
    book.images
        .iter()
        .find(|image| image.href == href)
        .map(|image| image.bytes.as_slice())
}

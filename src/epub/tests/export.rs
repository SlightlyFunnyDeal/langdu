//! Exporting a book and reading it back.
//!
//! What the export claims is a round trip, so that is what these check: a
//! book written out and read in again is the book, and the overlay names
//! exactly the sentences that were answered for.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use crate::epub::{AudioSource, Narration, read_book, write_book};
use crate::reader::{Block, BlockKind, Chapter, PageDirection, TocEntry};

use super::support::{
    CLIP, CLIP_TYPE, book, chapter, credits, entries_ending_in, every_sentence, exported, file_in,
    narrated,
};

/// The load-bearing claim: what is read back out is what went in, because
/// the sentences of that text are the keys the audio was found under.
#[test]
fn a_book_read_back_is_the_book_that_was_written() {
    let written = book(vec![
        chapter("第一章", "今天天氣很好。我們去公園。"),
        chapter("第二章", "他說：「好啊。」"),
    ]);

    let read = read_book(Cursor::new(narrated(&written))).expect("the book reads back");

    assert_eq!(read.title, written.title);
    assert_eq!(read.language, written.language);
    assert_eq!(read.chapters.len(), written.chapters.len());
    for (after, before) in read.chapters.iter().zip(&written.chapters) {
        assert_eq!(after.text, before.text, "the text");
        assert_eq!(after.blocks, before.blocks, "the blocks");
        assert_eq!(after.title, before.title, "the title");
    }
}

/// Every kind of block, and a chapter laid out as several, so the trip is
/// held to more than one paragraph.
#[test]
fn a_chapter_of_many_blocks_survives() {
    let text = "序章\n正文一句。\n引用的話。\n最後一段。";
    let written = book(vec![Chapter {
        title: Some("序".to_owned()),
        blocks: vec![
            Block {
                kind: BlockKind::Heading(1),
                span: 0..6,
            },
            Block::paragraph(7..22),
            Block {
                kind: BlockKind::Quote,
                span: 23..38,
            },
            Block {
                kind: BlockKind::Rule,
                span: 38..38,
            },
            Block::paragraph(39..54),
        ],
        text: text.to_owned(),
    }]);

    let read = read_book(Cursor::new(narrated(&written))).expect("the book reads back");

    assert_eq!(read.chapters[0].text, written.chapters[0].text);
    assert_eq!(read.chapters[0].blocks, written.chapters[0].blocks);
}

/// A sentence with no clip is absent from the overlay and present in the
/// text, which is what makes a half-read book exportable.
#[test]
fn only_the_sentences_answered_for_are_paired() {
    let written = book(vec![chapter("第一章", "第一句。第二句。第三句。")]);

    let archive = exported(&written, |sentence| {
        (sentence != "第二句。").then(|| every_sentence(sentence))
    });

    let smil = file_in(&archive, "OEBPS/overlay/chapter-001.smil");
    assert_eq!(smil.matches("<par ").count(), 2, "two of the three");
    assert!(smil.contains("#s1"));
    assert!(smil.contains("#s3"));
    assert!(
        !smil.contains("#s2"),
        "the unanswered sentence is not paired"
    );

    let read = read_book(Cursor::new(archive)).expect("the book reads back");
    assert_eq!(read.chapters[0].text, written.chapters[0].text);
}

/// What the caller answered for is counted, so a partial export can say so.
#[test]
fn what_was_carried_is_counted() {
    let written = book(vec![chapter("第一章", "第一句。第二句。第三句。")]);

    let mut bytes = Vec::new();
    let carried = write_book(
        written,
        &credits(),
        |sentence: &str| (sentence == "第一句。").then(|| every_sentence(sentence)),
        &mut bytes,
    )
    .expect("written");

    assert_eq!(carried.sentences, 3);
    assert_eq!(carried.narrated, 1);
}

/// One clip is one archive entry however many sentences read from it,
/// since a name is what an entry is.
#[test]
fn a_clip_named_twice_is_carried_once() {
    let written = book(vec![chapter("第一章", "重複。重複。")]);

    let archive = exported(&written, |_| {
        Some(Narration {
            name: "sameclip.opus".to_owned(),
            media_type: CLIP_TYPE.to_owned(),
            audio: AudioSource::Memory(CLIP.to_vec()),
            duration: Duration::from_millis(500),
        })
    });

    let clips = entries_ending_in(&archive, "opus");
    assert_eq!(clips, ["OEBPS/audio/sameclip.opus"]);
    assert_eq!(
        file_in(&archive, "OEBPS/overlay/chapter-001.smil")
            .matches("../audio/sameclip.opus")
            .count(),
        2,
        "both sentences point at it"
    );
}

/// A chapter nobody has spoken owns no overlay at all, rather than an
/// empty one for a reader to open and find nothing in.
#[test]
fn a_chapter_with_no_audio_has_no_overlay() {
    let written = book(vec![
        chapter("第一章", "有聲音。"),
        chapter("第二章", "沒有聲音。"),
    ]);

    let archive = exported(&written, |sentence| {
        (sentence == "有聲音。").then(|| every_sentence(sentence))
    });

    let overlays = entries_ending_in(&archive, "smil");
    assert_eq!(overlays, ["OEBPS/overlay/chapter-001.smil"]);

    let package = file_in(&archive, "OEBPS/package.opf");
    assert!(
        package.contains("media-overlay="),
        "the spoken chapter has one"
    );
    assert_eq!(
        package.matches("media-overlay=").count(),
        1,
        "and the silent one does not"
    );
}

/// The metadata a reader is shown: what read, what it was read from, and
/// how long the whole of it sounds for.
#[test]
fn the_reading_is_recorded_in_the_metadata() {
    let written = book(vec![chapter("第一章", "一句。二句。")]);

    let package = file_in(&narrated(&written), "OEBPS/package.opf");

    assert!(package.contains("<meta property=\"media:narrator\">vivian</meta>"));
    assert!(package.contains("qwen3-tts-0.6b"));
    assert!(
        package.contains("<meta property=\"media:duration\">0:00:03.000</meta>"),
        "two clips of a second and a half: {package}"
    );
    assert!(
        package.contains("refines=") && package.contains("0:00:03.000"),
        "and the overlay states its own"
    );
}

/// Exporting one book twice names it the same thing, since the name is
/// derived from the book rather than drawn.
#[test]
fn a_book_is_named_by_itself() {
    let written = book(vec![chapter("第一章", "一句話。")]);
    let other = book(vec![chapter("第一章", "另一句話。")]);

    let name_of = |archive: &[u8]| {
        file_in(archive, "OEBPS/package.opf")
            .lines()
            .find(|line| line.contains("dc:identifier"))
            .expect("an identifier")
            .to_owned()
    };

    assert_eq!(name_of(&narrated(&written)), name_of(&narrated(&written)));
    assert_ne!(name_of(&narrated(&written)), name_of(&narrated(&other)));
}

/// A book's own contents survive, and an entry pointing into a chapter
/// lands on the block it pointed into.
#[test]
fn the_contents_carry_over_with_their_places() {
    let text = "第一段。\n第二段。\n第三段。";
    let mut written = book(vec![Chapter {
        title: Some("整章".to_owned()),
        blocks: vec![
            Block::paragraph(0..12),
            Block::paragraph(13..25),
            Block::paragraph(26..38),
        ],
        text: text.to_owned(),
    }]);
    written.contents = vec![
        TocEntry {
            label: "開頭".to_owned(),
            depth: 0,
            chapter: 0,
            offset: 0,
        },
        TocEntry {
            label: "第三段".to_owned(),
            depth: 0,
            chapter: 0,
            offset: 26,
        },
    ];

    let archive = narrated(&written);
    let read = read_book(Cursor::new(archive.clone())).expect("the book reads back");

    let labels: Vec<_> = read.contents.iter().map(|one| one.label.as_str()).collect();
    assert_eq!(labels, ["開頭", "第三段"]);
    assert_eq!(read.contents[0].offset, 0, "the first opens the chapter");
    assert_eq!(
        read.contents[1].offset, 26,
        "and the second lands where it pointed"
    );
    assert!(file_in(&archive, "OEBPS/toc.xhtml").contains("#s3"));
}

/// An entry pointing part-way into a block survives the round trip: it is
/// written as the sentence it falls in and read back at that sentence's
/// own byte. A book packing a whole novel into one block has every one of
/// its entries inside a block, so landing at the block's top would land
/// all of them at the same word.
#[test]
fn an_entry_inside_a_block_names_the_sentence_and_lands_on_it() {
    let text = "第一句。第二句。";
    let mut written = book(vec![Chapter {
        title: Some("一段".to_owned()),
        blocks: vec![Block::paragraph(0..text.len())],
        text: text.to_owned(),
    }]);
    written.contents = vec![TocEntry {
        label: "第二句".to_owned(),
        depth: 0,
        chapter: 0,
        offset: 12,
    }];

    let archive = narrated(&written);

    assert!(
        file_in(&archive, "OEBPS/toc.xhtml").contains("#s2"),
        "the sentence is named"
    );
    let read = read_book(Cursor::new(archive)).expect("the book reads back");
    assert_eq!(read.contents[0].offset, 12, "and lands on that sentence");
    assert_eq!(&read.chapters[0].text[12..], "第二句。");
}

/// A vertically set book stays one, which is the spine's own claim rather
/// than anything the text says.
#[test]
fn a_rightward_spine_survives() {
    let mut written = book(vec![chapter("第一章", "直排的書。")]);
    written.direction = PageDirection::RightToLeft;

    let read = read_book(Cursor::new(narrated(&written))).expect("the book reads back");

    assert_eq!(read.direction, PageDirection::RightToLeft);
}

/// A clip the caller names rather than holds is read as the archive is
/// written, which is what keeps a whole book's audio off the heap.
#[test]
fn a_clip_named_as_a_file_is_written_from_it() {
    let directory = std::env::temp_dir().join(format!("langdu-export-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory of our own");
    let clip = directory.join("one.opus");
    std::fs::write(&clip, CLIP).expect("a clip on disk");

    let written = book(vec![chapter("第一章", "一句話。")]);
    let archive = exported(&written, |_| {
        Some(Narration {
            name: "one.opus".to_owned(),
            media_type: CLIP_TYPE.to_owned(),
            audio: AudioSource::File(PathBuf::from(&clip)),
            duration: Duration::from_millis(900),
        })
    });

    assert_eq!(file_in(&archive, "OEBPS/audio/one.opus").as_bytes(), CLIP);
    std::fs::remove_dir_all(&directory).ok();
}

/// A pasted text is a book of one chapter, and its sentences - which are
/// what the audio is keyed by - come back as they were, though the blank
/// lines between its paragraphs do not.
#[test]
fn a_pasted_text_keeps_its_sentences() {
    let text = "第一段。\n\n第二段。".to_owned();
    let written = book(vec![Chapter::from_text(text.clone())]);

    let read = read_book(Cursor::new(narrated(&written))).expect("the book reads back");

    let sentences = |source: &str| {
        crate::reader::split_sentences(source)
            .into_iter()
            .map(|span| source[span].to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(sentences(&read.chapters[0].text), sentences(&text));
    assert_eq!(read.chapters[0].text, "第一段。\n第二段。");
}

/// A book with nothing to call itself is still one a reader is obliged to
/// open: the format requires a title and a language, and a pasted text
/// gives neither.
#[test]
fn a_book_that_says_nothing_about_itself_still_states_a_title_and_a_language() {
    let mut written = book(vec![chapter("第一章", "一句話。")]);
    written.title = String::new();
    written.language = None;

    let archive = exported(&written, |_| None);
    let package = file_in(&archive, "OEBPS/package.opf");

    assert!(
        !package.contains("<dc:title></dc:title>") && package.contains("<dc:title>"),
        "a book with no title is given one: {package}"
    );
    assert!(package.contains("<dc:language>"), "and a language");
    assert!(
        !file_in(&archive, "OEBPS/toc.xhtml").contains("<title></title>"),
        "and its contents are headed by it"
    );
}

/// The one word of our own in the metadata says where it comes from,
/// which is what a checker demands of any that is not the format's.
#[test]
fn the_metadata_this_writes_declares_the_vocabulary_it_uses() {
    let written = book(vec![chapter("第一章", "一句話。")]);

    let package = file_in(&exported(&written, |_| None), "OEBPS/package.opf");

    assert!(package.contains("langdu:checkpoint"), "{package}");
    assert!(
        package.contains("prefix=") && package.contains("urn:langdu:vocabulary#"),
        "the prefix it is written under is undeclared: {package}"
    );
}

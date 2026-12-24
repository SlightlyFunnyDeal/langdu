//! Reading a book's narration back out of what the export wrote.
//!
//! The other end of the round trip `export.rs` checks: those tests hold
//! what is written, these hold that reading it back gives the sentences
//! that went in - which are the keys a cache finds a clip by, so anything
//! less means a book that has to be spoken again.

use std::io::Cursor;

use crate::epub::narration::Narrated;
use crate::epub::translation::Translated;
use crate::epub::{Imported, Opened, Wanted, read_book};

use super::support::{
    Both, CLIP, book, chapter, english_of, entries_ending_in, every_sentence, exported,
    exported_by, narrated, narrated_and_translated, saved,
};

/// The archive, opened - which is how everything a book carries of its
/// own is asked for.
fn opened(archive: Vec<u8>) -> Opened {
    Opened::read(Cursor::new(archive)).expect("the book opens")
}

/// Everything the archive carries, wanted.
fn heard(archive: Vec<u8>) -> (Vec<Narrated>, Imported) {
    let mut heard = Vec::new();
    let found = opened(archive).narration(|_| true, |one| heard.push(one));
    (heard, found)
}

/// The same, for the English a book carries.
fn englished(archive: Vec<u8>) -> (Vec<Translated>, Imported) {
    let mut read = Vec::new();
    let found = opened(archive).translation(|_| true, |one| read.push(one));
    (read, found)
}

/// The claim the whole round trip rests on: what an export was asked
/// about is what reading its narration back hands over, sentence for
/// sentence and byte for byte. Those strings are the cache's own keys, so
/// anything less means a book that has to be spoken again.
#[test]
fn a_book_hands_back_the_sentences_it_was_asked_about() {
    let written = book(vec![
        chapter("一", "第一句。第二句。"),
        chapter("二", "另一章的話。"),
    ]);
    let mut asked = Vec::new();
    let archive = exported(&written, |sentence| {
        asked.push(sentence.to_owned());
        Some(every_sentence(sentence))
    });

    let (read, found) = heard(archive);

    let said: Vec<String> = read.iter().map(|one| one.sentence.clone()).collect();
    assert_eq!(said, asked, "what was asked about is what came back");
    assert_eq!(found.paired, asked.len());
    assert_eq!(found.skipped, 0);
    assert!(
        read.iter().all(|one| one.audio == CLIP),
        "the clips are the ones that went in"
    );
}

/// A book read halfway exports as a book read halfway, so reading its
/// narration back gives only the half that was answered for - and the
/// rest is text with nothing said about it rather than a pair that fails.
#[test]
fn only_the_sentences_that_were_answered_for_come_back() {
    let written = book(vec![chapter("一", "說了這句。沒說這句。")]);
    let archive = exported(&written, |sentence| {
        (sentence == "說了這句。").then(|| every_sentence(sentence))
    });

    let (read, found) = heard(archive);

    assert_eq!(found.paired, 1);
    assert_eq!(
        found.skipped, 0,
        "an unspoken sentence is not a failed pair"
    );
    assert_eq!(read[0].sentence, "說了這句。");
}

/// One clip carried once and pointed at twice comes back for both of the
/// sentences pointing at it.
#[test]
fn a_clip_named_twice_comes_back_for_both_sentences() {
    let written = book(vec![chapter("一", "重複。重複。")]);
    let archive = narrated(&written);

    let (read, found) = heard(archive.clone());

    assert_eq!(found.paired, 2, "both pairs were honoured");
    assert_eq!(entries_ending_in(&archive, "opus").len(), 1);
    assert!(read.iter().all(|one| one.audio == CLIP));
}

/// A book is read through whatever the caller opened it as, which is what
/// lets a reader open one of gigabytes without holding it: nothing here
/// names a file, and a file reads as the same book its bytes do.
#[test]
fn a_book_read_from_a_file_is_the_book_its_bytes_read_as() {
    let written = book(vec![chapter("一", "第一句。"), chapter("二", "第二句。")]);
    let archive = narrated(&written);
    let at = saved("opened", &archive);

    let opened = read_book(std::fs::File::open(&at).expect("the file opens")).expect("it reads");
    let _ = std::fs::remove_file(&at);
    let read = read_book(Cursor::new(archive)).expect("the bytes read");

    assert_eq!(opened.title, read.title);
    assert_eq!(opened.chapters.len(), read.chapters.len());
    for (opened, read) in opened.chapters.iter().zip(&read.chapters) {
        assert_eq!(opened.text, read.text);
        assert_eq!(opened.blocks, read.blocks);
    }
}

/// The same claim for the English: what an export was asked to translate
/// is what reading its translation back hands over, sentence for sentence.
/// Those strings are the translation cache's keys, so anything less means
/// a book that has to be translated again.
#[test]
fn a_book_hands_back_the_english_it_was_asked_for() {
    let written = book(vec![
        chapter("一", "第一句。第二句。"),
        chapter("二", "另一章的話。"),
    ]);
    let mut asked = Vec::new();
    let archive = exported_by(
        &written,
        Both(
            |_: &str| None,
            |sentence: &str| {
                asked.push(sentence.to_owned());
                Some(english_of(sentence))
            },
        ),
    );

    let (read, found) = englished(archive);

    let said: Vec<String> = read.iter().map(|one| one.sentence.clone()).collect();
    assert_eq!(said, asked, "what was asked about is what came back");
    assert_eq!((found.paired, found.skipped), (asked.len(), 0));
    assert!(
        read.iter()
            .all(|one| one.english == english_of(&one.sentence)),
        "the English is what went in"
    );
}

/// A book translated halfway gives back the half it was answered for, and
/// the rest is text with nothing said about it.
#[test]
fn only_the_sentences_translated_come_back() {
    let written = book(vec![chapter("一", "譯了這句。沒譯這句。")]);
    let archive = exported_by(
        &written,
        Both(
            |_: &str| None,
            |sentence: &str| (sentence == "譯了這句。").then(|| english_of(sentence)),
        ),
    );

    let (read, found) = englished(archive);

    assert_eq!((found.paired, found.skipped), (1, 0));
    assert_eq!(read[0].sentence, "譯了這句。");
}

/// A book carrying both is read by either half alone, which is what lets
/// a session fill its two caches from one file.
#[test]
fn a_book_carrying_both_hands_back_both() {
    let written = book(vec![chapter("一", "第一句。第二句。")]);
    let archive = super::support::narrated_and_translated(&written);

    let (spoken, _) = heard(archive.clone());
    let (read, found) = englished(archive);

    assert_eq!(spoken.len(), 2);
    assert_eq!((found.paired, found.skipped), (2, 0));
    assert_eq!(read[1].sentence, "第二句。");
}

/// A stop ends the walk where it is asked, so an import a reader cancels
/// reads no clip past that point.
#[test]
fn a_walk_stopped_hands_nothing_more_over() {
    let written = book(vec![
        chapter("一", "第一句。第二句。第三句。"),
        chapter("二", "第四句。第五句。"),
    ]);
    let archive = exported(&written, |sentence| Some(every_sentence(sentence)));
    let mut said = Vec::new();
    let mut asked = 0;

    let found = opened(archive).narration_stoppable(
        |_| {
            asked += 1;
            if asked <= 2 {
                Wanted::Yes
            } else {
                Wanted::Stop
            }
        },
        |one: Narrated| said.push(one.sentence),
    );

    assert_eq!(said, ["第一句。", "第二句。"]);
    assert_eq!(found.paired, 2);
    assert_eq!(asked, 3, "nothing is asked about after the stop");
}

/// One open answers every question a reader has of a file, which is what
/// keeps a caller from parsing a novel's container three times over.
#[test]
fn one_open_answers_for_the_book_and_both_its_carryings() {
    let written = book(vec![chapter("一", "第一句。")]);
    let opened =
        Opened::read(Cursor::new(narrated_and_translated(&written))).expect("the book opens");

    assert_eq!(opened.book().expect("it reads").chapters.len(), 1);
    assert_eq!(opened.narration(|_| true, |_| {}).paired, 1);
    assert_eq!(opened.translation(|_| true, |_| {}).paired, 1);
}

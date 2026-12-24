//! What a stopped export leaves behind, and what one let run reports.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

use rust_i18n::t;

use super::partial::{partial_of, start_partial};
use super::{Carrying, carry};
use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::fixtures::{fixture_book, fixture_spoken, fixture_tone, partials_in, temp_dir};

const CHAPTERS: [&str; 3] = ["今天天氣很好。", "你好世界。", "我很好。"];

/// A book of three chapters whose every sentence the cache holds, to be
/// written into a directory of its own.
fn carrying(dir: &std::path::Path) -> Carrying {
    let mut clips = ClipCache::on_disk(None, "voice".to_owned());
    let tone = fixture_tone(1600, 440.0);
    for sentence in CHAPTERS {
        clips.insert(sentence.to_owned(), fixture_spoken(&tone));
    }
    let translations = TranslationCache::on_disk(None, "translator".to_owned());
    let narrator = crate::epub::Narrator {
        speaker: "speaker".to_owned(),
        checkpoint: "checkpoint".to_owned(),
    };
    let to = dir.join("book.audio.epub");
    Carrying::new(fixture_book(&CHAPTERS), narrator, &clips, &translations, to)
}

#[test]
fn an_export_says_each_clip_out_of_those_located() {
    let dir = temp_dir("carry-told");
    let mut told = Vec::new();

    let written = carry(carrying(&dir), &AtomicBool::new(false), |done, of| {
        told.push((done, of));
    });

    assert!(written.is_ok(), "{written:?}");
    assert_eq!(told, [(1, 3), (2, 3), (3, 3)]);
    assert!(dir.join("book.audio.epub").exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// Stopped between clips, it opens no more and leaves no archive,
/// finished or partial, under either name.
#[test]
fn a_stopped_export_stops_between_clips_and_writes_nothing() {
    let dir = temp_dir("carry-stopped");
    let carrying = carrying(&dir);
    let stop = AtomicBool::new(false);
    let mut told = Vec::new();

    let written = carry(carrying, &stop, |done, of| {
        told.push((done, of));
        stop.store(true, Ordering::Relaxed);
    });

    assert_eq!(written.err(), Some(t!("export.stopped").into_owned()));
    assert_eq!(told, [(1, 3)], "it carried on past the stop");
    let to = dir.join("book.audio.epub");
    assert!(!to.exists(), "a stopped export wrote its archive");
    assert_eq!(partials_in(&dir), [""; 0], "it left a partial");
    let _ = std::fs::remove_dir_all(dir);
}

/// Stopped once every clip is open, the copy itself refuses
/// to go on, and still nothing is left.
#[test]
fn an_export_stopped_while_writing_leaves_nothing() {
    let dir = temp_dir("carry-stopped-writing");
    let carrying = carrying(&dir);
    let stop = AtomicBool::new(false);

    let written = carry(carrying, &stop, |done, of| {
        stop.store(done == of, Ordering::Relaxed);
    });

    assert_eq!(written.err(), Some(t!("export.stopped").into_owned()));
    let to = dir.join("book.audio.epub");
    assert!(!to.exists(), "a stopped export wrote its archive");
    assert_eq!(partials_in(&dir), [""; 0], "it left a partial");
    let _ = std::fs::remove_dir_all(dir);
}

/// Neither writes into the other's file, nor takes it for one left behind.
#[test]
fn two_exports_to_one_path_write_two_partials() {
    let dir = temp_dir("carry-two");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let to = dir.join("book.audio.epub");
    // Asked first, since the second would wait on the first's lock for good.
    assert_ne!(partial_of(&to), partial_of(&to));

    let (mut first, _) = start_partial(&to).expect("the first starts");
    first.write_all(b"half a book").expect("writable");
    let _second = start_partial(&to).expect("the second starts");

    assert_eq!(partials_in(&dir).len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// What an export that was quit left is removed by the next to the same
/// path. Anything that may still be written, or is not an export's, stays.
#[test]
fn a_dead_partial_is_reaped_and_a_live_one_is_not() {
    let dir = temp_dir("carry-reaps");
    let carrying = carrying(&dir);
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let left = |name: &str, bytes: &str| {
        let at = dir.join(name);
        std::fs::write(&at, bytes).expect("a partial");
        at
    };
    left("book.audio.epub.1-0.part", "dead");
    let held = std::fs::File::open(left("book.audio.epub.1-1.part", "live")).expect("readable");
    held.lock().expect("the lock");
    left("book.audio.epub.1-2.part", "");
    left("book.audio.epub.+1-0.part", "nobody's");
    left("book.audio.epub.xyz.part", "a browser's");
    left("other.epub.1-0.part", "another book's");

    let written = carry(carrying, &AtomicBool::new(false), |_, _| {});

    assert!(written.is_ok(), "{written:?}");
    assert_eq!(
        partials_in(&dir),
        [
            "book.audio.epub.+1-0.part",
            "book.audio.epub.1-1.part",
            "book.audio.epub.1-2.part",
            "book.audio.epub.xyz.part",
            "other.epub.1-0.part",
        ]
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A book that cannot take its name is not left under the other.
#[test]
fn an_export_that_cannot_be_moved_leaves_nothing() {
    let dir = temp_dir("carry-unmoved");
    let carrying = carrying(&dir);
    std::fs::create_dir_all(dir.join("book.audio.epub/in-the-way")).expect("a folder there");

    let written = carry(carrying, &AtomicBool::new(false), |_, _| {});

    assert!(written.is_err(), "{written:?}");
    assert_eq!(partials_in(&dir), [""; 0], "it left a partial");
    let _ = std::fs::remove_dir_all(dir);
}

//! The export driven against a voice that answers the way the thread does.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::common::batch::Batch;
use rust_i18n::t;

use super::{Progress, asked_for, drive};
use crate::client::cache::{ClipCache, TranslationCache};
use crate::client::export::{Carrying, carry};
use crate::client::fixtures::{SAMPLE_RATE, fixture_book, fixture_spoken, fixture_tone, temp_dir};
use crate::client::kept::Kept;
use crate::client::voice::{Speech, SpeechDouble};

const CHAPTERS: [&str; 2] = ["今天天氣很好。你好世界。", "我很好。他也好。"];

/// Rows one pass carries under test.
const WIDTH: usize = 2;

/// How long the responder waits on a request before looking again.
const POLL: Duration = Duration::from_millis(5);

/// What the responder does with a batch to translate.
#[derive(Clone, Copy)]
enum Translating {
    Answers,
    IsLost,
}

/// A thread answering every batch the voice asks for, and every sentence
/// it was asked to speak.
struct Responder {
    asked: Arc<Mutex<Vec<String>>>,
    thread: JoinHandle<()>,
}

impl Responder {
    fn start(double: SpeechDouble, translating: Translating) -> Self {
        double.loaded(SAMPLE_RATE);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&asked);
        let thread = thread::spawn(move || {
            loop {
                let next = double
                    .requests
                    .lock()
                    .expect("the requests")
                    .recv_timeout(POLL);
                let batch = match next {
                    Ok(request) => request.batch,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                kept.lock()
                    .expect("the record")
                    .extend_from_slice(batch.sentences());
                answer(&double, batch, translating);
            }
        });
        Self { asked, thread }
    }

    /// Every sentence it was asked for, once the voice has let it go.
    fn asked(self, speech: Speech) -> Vec<String> {
        drop(speech);
        self.thread.join().expect("the responder ends");
        Arc::try_unwrap(self.asked)
            .expect("the only record")
            .into_inner()
            .expect("the record")
    }
}

/// What the thread would have said of `batch`.
fn answer(double: &SpeechDouble, batch: Batch, translating: Translating) {
    match (batch, translating) {
        (Batch::Speak(sentences), _) => {
            for sentence in sentences {
                double.spoke(&sentence, 0.1);
            }
        }
        (Batch::Translate(rows) | Batch::Retranslate(rows), Translating::Answers) => {
            for row in rows {
                double.translated(&row, "English");
            }
        }
        (Batch::Translate(_) | Batch::Retranslate(_), Translating::IsLost) => {
            double.translator_lost("gone");
        }
    }
}

fn caches() -> (ClipCache, TranslationCache) {
    (
        ClipCache::on_disk(None, "voice".to_owned()),
        TranslationCache::on_disk(None, "translator".to_owned()),
    )
}

#[test]
fn every_chapter_is_spoken_into_the_cache() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let responder = Responder::start(double, Translating::Answers);
    let (mut clips, mut translations) = caches();
    let mut finished = Vec::new();

    let failed = drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        false,
        |progress| finished.push(progress),
    )
    .expect("the voice answered");

    assert!(failed.is_empty(), "{failed:?}");
    for sentence in ["今天天氣很好。", "你好世界。", "我很好。", "他也好。"] {
        assert!(clips.holds(sentence), "{sentence} was not spoken");
    }
    assert_eq!(
        finished,
        vec![
            Progress::Finished("第1章".to_owned()),
            Progress::Finished("第2章".to_owned())
        ]
    );
    responder.asked(speech);
}

/// What an earlier export or a reading left in the cache is not asked for
/// again, which is what lets a stopped export pick up where it was.
#[test]
fn what_the_cache_holds_is_not_asked_for_again() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let responder = Responder::start(double, Translating::Answers);
    let (mut clips, mut translations) = caches();
    let tone = fixture_tone(SAMPLE_RATE as usize / 10, 440.0);
    for sentence in ["今天天氣很好。", "你好世界。"] {
        clips.insert(sentence.to_owned(), fixture_spoken(&tone));
    }

    drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        false,
        |_| {},
    )
    .expect("the voice answered");

    let asked: HashSet<_> = responder.asked(speech).into_iter().collect();
    let expected: HashSet<_> = ["我很好。", "他也好。"].map(str::to_owned).into();
    assert_eq!(asked, expected);
}

/// Another langdu may speak the same book while this export loads its voice,
/// and a chapter it finished is reported as any other is.
#[test]
fn what_another_langdu_made_since_is_not_asked_for_again() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let responder = Responder::start(double, Translating::Answers);
    let dir = temp_dir("headless-shared");
    let opened = || ClipCache::on_disk(Some(dir.clone()), "voice".to_owned());
    let (mut clips, mut theirs) = (opened(), opened());
    let (_, mut translations) = caches();
    let tone = fixture_tone(SAMPLE_RATE as usize / 10, 440.0);
    for sentence in ["你好世界。", "我很好。", "他也好。"] {
        theirs.insert(sentence.to_owned(), fixture_spoken(&tone));
    }
    let mut told = Vec::new();

    drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        false,
        |progress| told.push(progress),
    )
    .expect("the voice answered");

    assert_eq!(responder.asked(speech), ["今天天氣很好。"]);
    assert_eq!(
        told,
        ["第2章", "第1章"].map(|title| Progress::Finished(title.to_owned()))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// With nothing left to ask, the export is over on the turn it finds that out,
/// and its chapters are still reported.
#[test]
fn a_book_another_langdu_made_whole_is_finished_without_a_pass() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let responder = Responder::start(double, Translating::Answers);
    let dir = temp_dir("headless-shared-whole");
    let opened = || ClipCache::on_disk(Some(dir.clone()), "voice".to_owned());
    let (mut clips, mut theirs) = (opened(), opened());
    let (_, mut translations) = caches();
    let tone = fixture_tone(SAMPLE_RATE as usize / 10, 440.0);
    for sentence in ["今天天氣很好。", "你好世界。", "我很好。", "他也好。"] {
        theirs.insert(sentence.to_owned(), fixture_spoken(&tone));
    }
    let mut told = Vec::new();

    drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        false,
        |progress| told.push(progress),
    )
    .expect("the voice answered");

    assert!(responder.asked(speech).is_empty(), "the voice was asked");
    assert_eq!(
        told,
        ["第1章", "第2章"].map(|title| Progress::Finished(title.to_owned()))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A translator that goes takes its chapters with it, and the voice still
/// speaks the book.
#[test]
fn a_lost_translator_fails_its_chapters_and_the_speaking_goes_on() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let responder = Responder::start(double, Translating::IsLost);
    let (mut clips, mut translations) = caches();

    let failed = drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        true,
        |_| {},
    )
    .expect("the voice answered");

    assert_eq!(failed, vec!["第1章".to_owned(), "第2章".to_owned()]);
    assert!(clips.holds("他也好。"), "the speaking stopped with it");
    responder.asked(speech);
}

/// English kept from before needs no translator, so a chapter that has all of
/// its own does not fail where there is none.
#[test]
fn a_chapter_whose_english_is_kept_needs_no_translator() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    double.translator_lost("gone");
    let responder = Responder::start(double, Translating::IsLost);
    let (mut clips, mut translations) = caches();
    for sentence in ["我很好。", "他也好。"] {
        translations.insert(sentence.to_owned(), "English".to_owned());
    }

    let failed = drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        true,
        |_| {},
    )
    .expect("the voice answered");

    assert_eq!(failed, vec!["第1章".to_owned()]);
    responder.asked(speech);
}

/// What was spoken is what the book carries.
#[test]
fn the_written_book_carries_every_spoken_sentence() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let responder = Responder::start(double, Translating::Answers);
    let (mut clips, mut translations) = caches();
    drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        true,
        |_| {},
    )
    .expect("the voice answered");
    responder.asked(speech);
    let dir = temp_dir("headless-export");
    let to = dir.join("book.audio.epub");

    let narrator = crate::epub::Narrator {
        speaker: "speaker".to_owned(),
        checkpoint: "checkpoint".to_owned(),
    };
    let carrying = Carrying::new(book, narrator, &clips, &translations, to.clone());
    let stop = AtomicBool::new(false);
    let written = carry(carrying, &stop, |_, _| {}).expect("the book is written");

    assert_eq!(written.sentences, 4);
    assert_eq!(written.narrated, 4);
    assert_eq!(written.translated, 4);
    let file = std::fs::File::open(&to).expect("the archive");
    let read = crate::epub::read_book(file).expect("a book");
    assert_eq!(read.chapters.len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// A book the cache already holds whole is finished without asking the
/// voice anything, which is what a second export of it is.
#[test]
fn a_book_the_cache_holds_whole_is_finished_without_a_pass() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let responder = Responder::start(double, Translating::Answers);
    let (mut clips, mut translations) = caches();
    let tone = fixture_tone(SAMPLE_RATE as usize / 10, 440.0);
    for sentence in ["今天天氣很好。", "你好世界。", "我很好。", "他也好。"] {
        clips.insert(sentence.to_owned(), fixture_spoken(&tone));
    }
    let mut told = Vec::new();

    let failed = drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        false,
        |progress| told.push(progress),
    )
    .expect("the voice answered");

    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(responder.asked(speech).is_empty(), "the voice was asked");
}

/// A thread that goes with a pass in flight ends the export, which waits on
/// nothing but what that thread says.
#[test]
fn a_voice_that_goes_mid_pass_ends_the_export() {
    let book = fixture_book(&CHAPTERS);
    let (mut speech, double) = Speech::doubled(WIDTH);
    let (mut clips, mut translations) = caches();
    let goes = thread::spawn(move || {
        double.loaded(SAMPLE_RATE);
        let asked = double.requests.lock().expect("the requests").recv();
        assert!(asked.is_ok(), "nothing was asked");
    });

    let failed = drive(
        &book,
        &mut speech,
        (&mut clips, &mut translations),
        false,
        |_| {},
    );

    assert_eq!(failed, Err(t!("voice.thread-ended").into_owned()));
    goes.join().expect("the pass was asked for");
}

/// Asked of the wait itself: the export looks again after it, and would
/// hear of a thread that went from that look too.
#[test]
fn waiting_on_a_voice_that_has_gone_says_it_went() {
    let (speech, double) = Speech::doubled(WIDTH);
    drop(double);

    assert!(!speech.wait_reply().is_empty());
}

/// A kept copy named by its path is the article it keeps, written under its
/// title where the export was asked for, never beside the copy; a reader's
/// own file is written beside itself, and a path named is taken.
#[test]
fn a_kept_copy_is_exported_as_its_article_and_not_among_the_copies() {
    let dir = temp_dir("headless-copy");
    let kept = Kept::at(dir.join("articles"));
    let page = "<title>颱風</title><body><p>颱風今晚登陸。</p></body>";
    kept.keep_page("https://news.example/a", page);
    let copy = kept.find("https://news.example/a").expect("kept");
    let own = dir.join("短文.txt");
    std::fs::write(&own, "你好。").expect("written");

    let (book, to) = asked_for((&copy, None), &kept).expect("the copy");
    assert_eq!(book.title, "颱風");
    assert!(
        !book.chapters[0].text.contains('<'),
        "the markup would be read aloud"
    );
    assert_eq!(to, Path::new("颱風.audio.epub"));

    let (_, to) = asked_for((&own, None), &kept).expect("the file");
    assert_eq!(to, dir.join("短文.audio.epub"));
    let (_, to) = asked_for((&copy, Some(&own)), &kept).expect("the copy");
    assert_eq!(to, own);
}

/// A page is fetched as it is now, though a copy of it is kept: nothing
/// answers this address.
#[test]
fn a_page_is_exported_as_it_is_now_not_from_its_copy() {
    let url = "http://127.0.0.1:9/a";
    let kept = Kept::at(temp_dir("headless-page"));
    kept.keep_text(url, "颱風", "颱風今晚登陸。");

    assert!(asked_for((Path::new(url), None), &kept).is_err());
}

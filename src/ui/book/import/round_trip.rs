//! The whole trip with no model in it: a book saved with what a session
//! gave it, opened by a session that has been given nothing.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::epub::{Answers, AudioSource, Credits, Narration, write_book};
use crate::reader::{Block, Book, Chapter};

use super::{Landed, fill, told};
use crate::common::clip::opus::MEDIA_TYPE;
use crate::ui::queue::tasks::{Task, Tasks};
use crate::ui::test_harness::{
    FIXTURE_TRANSLATOR, choose_file, clear_shelved, fixture_clip, fixture_narrator,
    fixture_translations, headless_app, settle, shelved_file, temp_dir,
};
use crate::ui::voice::cache::{ClipCache, TranslationCache};
use rust_i18n::t;

/// The stop of an import nobody cancels.
static GOING: AtomicBool = AtomicBool::new(false);

/// A cache keeping its English beside the clips, so that one
/// directory is one session's.
fn translations(dir: &std::path::Path) -> TranslationCache {
    fixture_translations(Some(dir.to_owned()))
}

/// What a book carries of its own, for a test that writes one.
struct Carries<'a> {
    clips: bool,
    english: &'a [(&'a str, &'a str)],
    said: i16,
}

impl Answers for &mut Carries<'_> {
    fn narration(&mut self, _sentence: &str) -> Option<Narration> {
        if !self.clips {
            return None;
        }
        self.said += 1;
        Some(Narration {
            name: format!("{:016x}.opus", self.said),
            media_type: MEDIA_TYPE.to_owned(),
            audio: AudioSource::Memory(fixture_clip(self.said * 100)),
            duration: Duration::from_secs(1),
        })
    }

    fn translation(&mut self, sentence: &str) -> Option<String> {
        self.english
            .iter()
            .find(|(said, _)| *said == sentence)
            .map(|(_, english)| (*english).to_owned())
    }
}

/// A book of two sentences carrying whatever `carries` answers for.
fn saved_book(dir: &std::path::Path, name: &str, mut carries: Carries) -> std::path::PathBuf {
    let text = "第一句。第二句。";
    let book = Book {
        title: "有聲".to_owned(),
        chapters: vec![Chapter {
            title: Some("一".to_owned()),
            blocks: vec![Block::paragraph(0..text.len())],
            text: text.to_owned(),
        }],
        ..Book::default()
    };

    let mut archive = Vec::new();
    write_book(
        book,
        &Credits {
            narrator: fixture_narrator(),
            translator: Some(FIXTURE_TRANSLATOR.to_owned()),
        },
        &mut carries,
        &mut archive,
    )
    .expect("the book is written");

    std::fs::create_dir_all(dir).expect("the directory is writable");
    let at = dir.join(name);
    std::fs::write(&at, &archive).expect("the file is writable");
    at
}

/// The same, with every sentence spoken and none of it translated.
pub(super) fn narrated_book(dir: &std::path::Path) -> std::path::PathBuf {
    saved_book(
        dir,
        "book.audio.epub",
        Carries {
            clips: true,
            english: &[],
            said: 0,
        },
    )
}

/// The whole of saving a book, end to end and without a voice: a
/// book spoken into one session's cache, saved, and opened by a
/// session that has never heard any of it, which holds every sentence
/// the first one spoke, and keeps them for the next.
#[test]
fn a_book_saved_with_its_audio_opens_already_spoken() {
    let dir = temp_dir("round-trip");
    let at = narrated_book(&dir);
    let later = || crate::client::cache::ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());

    opens_already_spoken(&at, &dir, later());

    assert!(later().holds("第一句。"), "the next session has to ask");
    let _ = std::fs::remove_dir_all(&dir);
}

/// So does one that keeps no directory, as in a page of a browser, where
/// nothing else has the audio and there may be no voice to ask.
#[test]
fn a_book_saved_with_its_audio_plays_with_nowhere_to_write() {
    let dir = temp_dir("round-trip-held");
    let at = narrated_book(&dir);

    opens_already_spoken(&at, &dir, crate::client::cache::ClipCache::default());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Opens the book at `at` with `clips`, which has heard none of it, and holds
/// it to having heard it all.
fn opens_already_spoken(
    at: &std::path::Path,
    dir: &std::path::Path,
    mut clips: crate::client::cache::ClipCache,
) {
    assert!(!clips.holds("第一句。"), "it has not heard anything yet");
    let (says, heard) = crate::client::wake::channel();
    let (into, english) = (clips.depositor(), translations(dir).depositor());

    let found = fill(at, into, english, &says, &GOING);

    drop(says);
    assert_eq!((found.clips.paired, found.clips.skipped), (2, 0));
    for landed in &heard {
        if let Landed::Clip(clip) = landed {
            clips.deposited(clip);
        }
    }
    for sentence in ["第一句。", "第二句。"] {
        assert_eq!(clips.get(sentence).expect("it plays").sample_rate, 24_000);
    }
}

/// Opening the same book again fills nothing and says nothing: every
/// sentence is already held, so no clip is read and there is no news.
/// This is what keeps a second opening costing the book's text rather
/// than its gigabytes.
#[test]
fn a_book_opened_again_reads_none_of_its_audio() {
    let dir = temp_dir("round-trip-again");
    let at = narrated_book(&dir);

    let clips = ClipCache(crate::client::cache::ClipCache::on_disk(
        Some(dir.clone()),
        "vivian".to_owned(),
    ));
    let (says, _heard) = crate::client::wake::channel();
    let first = fill(
        &at,
        clips.depositor(),
        translations(&dir).depositor(),
        &says,
        &GOING,
    );
    assert_eq!(first.clips.paired, 2, "the first opening filled the cache");

    let again = ClipCache(crate::client::cache::ClipCache::on_disk(
        Some(dir.clone()),
        "vivian".to_owned(),
    ));
    let (says, _heard) = crate::client::wake::channel();
    let second = fill(
        &at,
        again.depositor(),
        translations(&dir).depositor(),
        &says,
        &GOING,
    );

    assert_eq!(second.clips.paired, 0, "it filled what was already there");
    assert_eq!(second.clips.skipped, 0, "and passing over is not refusing");
    assert!(told(second).is_none(), "a reopening was announced");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same of its English, end to end and with no model anywhere:
/// a book translated into one session's cache, saved, and opened by a
/// session that has never seen any of it, which holds every sentence
/// the first one translated.
#[test]
fn a_book_saved_with_its_english_opens_already_translated() {
    let dir = temp_dir("round-trip-english");
    let at = saved_book(
        &dir,
        "book.epub",
        Carries {
            clips: false,
            english: &[("第一句。", "The first."), ("第二句。", "The second.")],
            said: 0,
        },
    );

    let cache = translations(&dir);
    assert!(!cache.holds("第一句。"), "it has seen nothing yet");
    let (says, heard) = crate::client::wake::channel();
    let found = fill(
        &at,
        ClipCache::default().depositor(),
        cache.depositor(),
        &says,
        &GOING,
    );
    drop(says);

    assert_eq!((found.english.paired, found.english.skipped), (2, 0));
    let mut later = translations(&dir);
    assert!(later.holds("第一句。"), "the first sentence is not held");
    later.read_in("第一句。");
    assert_eq!(later.english("第一句。"), Some("The first."));
    assert_eq!(heard.iter().count(), 2, "both were reported landing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A session keeping no directory still holds what a book carried, in
/// memory: the cache holds every translation there anyway, where a
/// book's audio is gigabytes with nowhere to go.
#[test]
fn a_session_with_nowhere_to_write_still_takes_the_english() {
    let dir = temp_dir("round-trip-no-cache");
    let at = saved_book(
        &dir,
        "book.epub",
        Carries {
            clips: false,
            english: &[("第一句。", "The first.")],
            said: 0,
        },
    );

    let mut cache = TranslationCache::default();
    let (says, heard) = crate::client::wake::channel();
    let found = fill(
        &at,
        ClipCache::default().depositor(),
        cache.depositor(),
        &says,
        &GOING,
    );
    drop(says);
    for landed in heard {
        let Landed::English {
            sentence,
            english,
            stored,
        } = landed
        else {
            continue;
        };
        assert!(!stored, "a session with nowhere to write wrote something");
        cache.deposited(sentence, english, stored);
    }

    assert_eq!(found.english.paired, 1);
    assert_eq!(cache.english("第一句。"), Some("The first."));
    let _ = std::fs::remove_dir_all(&dir);
}

/// English this session holds with nowhere to write it is still its own
/// answer: a book carrying another for the sentence does not replace it.
#[test]
fn a_session_keeps_its_own_english_over_a_book_s() {
    let dir = temp_dir("round-trip-own-english");
    let at = saved_book(
        &dir,
        "book.epub",
        Carries {
            clips: false,
            english: &[("第一句。", "The first."), ("第二句。", "The second.")],
            said: 0,
        },
    );

    let mut cache = TranslationCache::default();
    cache.insert("第一句。".to_owned(), "Sentence one.".to_owned());
    let (says, heard) = crate::client::wake::channel();
    let found = fill(
        &at,
        ClipCache::default().depositor(),
        cache.depositor(),
        &says,
        &GOING,
    );
    drop(says);
    for landed in heard {
        if let Landed::English {
            sentence,
            english,
            stored,
        } = landed
        {
            cache.deposited(sentence, english, stored);
        }
    }

    assert_eq!(cache.english("第一句。"), Some("Sentence one."));
    assert_eq!(cache.english("第二句。"), Some("The second."));
    assert_eq!(found.english.paired, 1, "only what was missing was taken");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Opening the same book again takes none of its English, for the
/// reason it reads none of its audio: every sentence is answered for.
#[test]
fn a_book_opened_again_takes_none_of_its_english() {
    let dir = temp_dir("round-trip-english-again");
    let at = saved_book(
        &dir,
        "book.epub",
        Carries {
            clips: false,
            english: &[("第一句。", "The first.")],
            said: 0,
        },
    );

    let (says, _heard) = crate::client::wake::channel();
    let first = fill(
        &at,
        ClipCache::default().depositor(),
        translations(&dir).depositor(),
        &says,
        &GOING,
    );
    assert_eq!(first.english.paired, 1, "the first opening filled it");

    let (says, _heard) = crate::client::wake::channel();
    let second = fill(
        &at,
        ClipCache::default().depositor(),
        translations(&dir).depositor(),
        &says,
        &GOING,
    );

    assert_eq!(second.english.paired, 0, "it took what was already there");
    assert_eq!(second.english.skipped, 0, "passing over is not refusing");
    assert!(told(second).is_none(), "a reopening was announced");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A book carrying both fills both caches from one reading, which is
/// what a session opening a saved book does.
#[test]
fn a_book_carrying_both_fills_both_caches() {
    crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
    let dir = temp_dir("round-trip-both");
    let at = saved_book(
        &dir,
        "book.epub",
        Carries {
            clips: true,
            english: &[("第一句。", "The first."), ("第二句。", "The second.")],
            said: 0,
        },
    );

    let clips = ClipCache(crate::client::cache::ClipCache::on_disk(
        Some(dir.clone()),
        "vivian".to_owned(),
    ));
    let (says, _heard) = crate::client::wake::channel();
    let found = fill(
        &at,
        clips.depositor(),
        translations(&dir).depositor(),
        &says,
        &GOING,
    );

    assert_eq!((found.clips.paired, found.english.paired), (2, 2));
    assert_eq!(
        told(found).as_deref(),
        Some("已匯入 2 句聲音、2 句譯文"),
        "what it took of each kind"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Cancelled before it starts, an import's walk reads nothing: no clip and
/// no English lands.
#[test]
fn a_stopped_walk_reads_nothing() {
    let dir = temp_dir("round-trip-stopped");
    let at = narrated_book(&dir);
    let clips = ClipCache(crate::client::cache::ClipCache::on_disk(
        Some(dir.clone()),
        "vivian".to_owned(),
    ));
    let (says, _heard) = crate::client::wake::channel();
    let stop = AtomicBool::new(true);

    let found = fill(
        &at,
        clips.depositor(),
        translations(&dir).depositor(),
        &says,
        &stop,
    );

    assert_eq!(found.clips.paired, 0, "the walk went on past the stop");
    let later = ClipCache(crate::client::cache::ClipCache::on_disk(
        Some(dir.clone()),
        "vivian".to_owned(),
    ));
    assert!(!later.holds("第一句。"), "a clip was read after the stop");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An EPUB opened mid-session has what it carries read in, the way one
/// opened at the start does, listed on the jobs screen as it goes.
#[test]
fn an_epub_opened_mid_session_is_imported() {
    let dir = temp_dir("round-trip-mid-session");
    let at = narrated_book(&dir);
    let mut app = headless_app();

    choose_file(&mut app, &at);
    settle(&mut app);

    let listed = app
        .world()
        .resource::<Tasks>()
        .rows()
        .next()
        .map(Task::cells);
    let listed = listed.expect("no import was listed");
    assert_eq!(listed[0], "book.audio.epub");
    assert_eq!(listed[1], t!("jobs.kind.import"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A text carries nothing of its own, so opening one starts nothing.
#[test]
fn a_text_opened_mid_session_is_not_imported() {
    let book = shelved_file("round-trip-text", "短文.txt", "今天天氣很好。".as_bytes());
    let mut app = headless_app();

    choose_file(&mut app, &book);
    settle(&mut app);

    assert!(app.world().resource::<Tasks>().rows().next().is_none());
    assert!(!app.world().contains_resource::<super::Importing>());
    clear_shelved(&book);
}

/// A session started on an EPUB reads it in from the first frame, listed
/// the same way.
#[test]
fn an_epub_opened_at_the_start_is_imported() {
    let dir = temp_dir("round-trip-at-start");
    let at = narrated_book(&dir);
    let session = crate::ui::app::Session {
        narration: Some(at),
        ..crate::ui::test_harness::fixture_session(None)
    };
    let mut app = crate::ui::test_harness::headless_session_app(None, session);
    settle(&mut app);

    let listed = app
        .world()
        .resource::<Tasks>()
        .rows()
        .next()
        .map(Task::cells);
    assert_eq!(
        listed.map(|cells| cells[1].clone()),
        Some(t!("jobs.kind.import").into_owned())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

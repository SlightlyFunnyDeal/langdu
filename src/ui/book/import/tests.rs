//! What a landing import does to the caches, and what it says.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use crate::epub::Imported;

use super::round_trip::narrated_book;
use super::{Deposited, Found, Importing, landing, told};
use crate::ui::app::Session;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::{TaskKind, Tasks};
use crate::ui::test_harness::{
    confirm, fixture_book, fixture_clip, fixture_narrator, fixture_spoken, fixture_translations,
    headless_app, headless_session_app, jobs_screen, read_text, run_command, settle, temp_dir,
    until_gone,
};
use crate::ui::voice::cache::{ClipCache, TranslationCache};
use rust_i18n::t;

/// A session reading `text`, with a clip directory of its own and the
/// clip for it already written there, under the name answered with.
fn deposited_app(name: &str, text: &str, audio: &[u8]) -> (bevy_app::App, PathBuf, Deposited) {
    let dir = temp_dir(name);
    let clips = ClipCache(crate::client::cache::ClipCache::on_disk(
        Some(dir.clone()),
        "vivian".to_owned(),
    ));
    let landed = clips
        .depositor()
        .deposit(text.to_owned(), audio.to_vec())
        .expect("the clip lands");
    let app = headless_session_app(
        Some(fixture_book(&[text])),
        Session {
            translations: fixture_translations(None),
            clips,
            narrator: fixture_narrator(),
            origin: None,
            equipment: crate::ui::test_harness::fixture_equipment(),
            positions: None,
            narration: None,
            ..crate::ui::test_harness::fixture_session(None)
        },
    );
    (app, dir, landed)
}

/// The same, with an import already landing that clip into it.
fn importing_app(name: &str, text: &str, audio: &[u8]) -> (bevy_app::App, PathBuf) {
    let (mut app, dir, landed) = deposited_app(name, text, audio);
    let landing = landing(
        vec![landed],
        &[],
        Found {
            clips: Imported {
                paired: 1,
                skipped: 0,
            },
            english: Imported::default(),
        },
        &mut app.world_mut().resource_mut::<Tasks>(),
    );
    app.insert_resource(landing);
    (app, dir)
}

/// The same for the English: a sentence a book carried a translation
/// for is one the reader holds, so nothing asks the model for it.
#[test]
fn a_landed_english_is_one_the_reader_holds() {
    let mut app = headless_session_app(
        Some(fixture_book(&["今天天氣很好。"])),
        Session {
            translations: fixture_translations(None),
            clips: ClipCache::default(),
            narrator: fixture_narrator(),
            origin: None,
            equipment: crate::ui::test_harness::fixture_equipment(),
            positions: None,
            narration: None,
            ..crate::ui::test_harness::fixture_session(None)
        },
    );
    let landing = landing(
        Vec::new(),
        &[("今天天氣很好。", "The weather is fine today.")],
        Found {
            clips: Imported::default(),
            english: Imported {
                paired: 1,
                skipped: 0,
            },
        },
        &mut app.world_mut().resource_mut::<Tasks>(),
    );
    app.insert_resource(landing);

    app.update();

    let cache = app.world().resource::<TranslationCache>();
    assert!(cache.holds("今天天氣很好。"), "the landed English is lost");
    assert_eq!(
        cache.english("今天天氣很好。"),
        Some("The weather is fine today."),
        "it is not what the book said"
    );
}

/// What the import is for: a sentence the book carried audio for is
/// one the reader holds, so nothing asks the voice to speak it.
#[test]
fn a_landed_clip_is_one_the_reader_holds() {
    let (mut app, dir) = importing_app("import-lands", "今天天氣很好。", &fixture_clip(1024));

    app.update();

    let clips = app.world().resource::<ClipCache>();
    assert!(clips.holds("今天天氣很好。"), "the landed clip is not held");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An import that took something says so, once it is done.
#[test]
fn an_import_that_took_something_says_so() {
    let (mut app, dir) = importing_app("import-says", "今天天氣很好。", &fixture_clip(1024));

    app.update();

    let said = app
        .world()
        .resource::<Toasts>()
        .standing()
        .any(|toast| toast.contains("已匯入"));
    assert!(said, "the import said nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A pasted text and a plain text file carry nothing of their own, so
/// nothing is opened looking for it.
#[test]
fn a_book_that_names_no_file_starts_no_import() {
    let mut app = headless_session_app(
        Some(fixture_book(&["今天天氣很好。"])),
        Session {
            translations: fixture_translations(None),
            clips: ClipCache::default(),
            narrator: fixture_narrator(),
            origin: None,
            equipment: crate::ui::test_harness::fixture_equipment(),
            positions: None,
            narration: None,
            ..crate::ui::test_harness::fixture_session(None)
        },
    );

    app.update();

    assert!(
        !app.world().contains_resource::<super::Importing>(),
        "a book with no file of its own was opened anyway"
    );
}

/// An import says what it did only when it did something: a book with
/// nothing of its own and a book reopened with every answer already
/// held are both a reader opening a book, not news.
#[test]
fn an_import_that_did_nothing_says_nothing() {
    assert!(told(Found::default()).is_none());
    assert!(told(found(0, 4, 0, 0)).is_none());
}

#[test]
fn an_import_says_what_it_took_and_what_it_passed_over() {
    crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
    assert_eq!(
        told(found(12, 0, 0, 0)).as_deref(),
        Some("已匯入 12 句聲音")
    );
    assert_eq!(
        told(found(12, 3, 0, 0)).as_deref(),
        Some("已匯入 12 句聲音（3 句略過）")
    );
}

/// Each kind is said only where it took something, so a book with
/// only one of the two does not report the other as nothing.
#[test]
fn an_import_says_each_kind_it_took() {
    crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
    assert_eq!(told(found(0, 0, 8, 0)).as_deref(), Some("已匯入 8 句譯文"));
    assert_eq!(
        told(found(12, 0, 8, 0)).as_deref(),
        Some("已匯入 12 句聲音、8 句譯文")
    );
    assert_eq!(
        told(found(12, 1, 8, 2)).as_deref(),
        Some("已匯入 12 句聲音、8 句譯文（3 句略過）"),
        "what was passed over is counted across both"
    );
}

const fn found(clips: usize, missed: usize, english: usize, unread: usize) -> Found {
    Found {
        clips: Imported {
            paired: clips,
            skipped: missed,
        },
        english: Imported {
            paired: english,
            skipped: unread,
        },
    }
}

/// An import standing in flight and listed, heard from through the end
/// returned and stopped through the flag.
fn standing(app: &mut bevy_app::App) -> (Sender<super::Landed>, Arc<AtomicBool>) {
    let (says, heard) = std::sync::mpsc::channel();
    let (task, stop) = app
        .world_mut()
        .resource_mut::<Tasks>()
        .start_stoppable(TaskKind::Import {
            from: "book.epub".into(),
        });
    app.insert_resource(super::Importing {
        heard: std::sync::Mutex::new(heard),
        task,
        landed: 0,
    });
    (says, stop)
}

/// Cancelled, an import's walk is told to stop and the import let go of;
/// what landed before stays, and the row counted it.
#[test]
fn a_cancelled_import_is_let_go_of_keeping_what_landed() {
    let mut app = headless_app();
    let (says, stop) = standing(&mut app);
    says.send(english("今天天氣很好。")).expect("listening");
    jobs_screen(&mut app);
    assert_eq!(cells(&app)[3], t!("jobs.landed", count = 1));

    run_command(&mut app, "job-cancel");
    settle(&mut app);

    assert!(stop.load(Ordering::Relaxed), "the walk was not told");
    assert!(
        says.send(english("你好世界。")).is_err(),
        "it is still heard"
    );
    assert!(!app.world().contains_resource::<super::Importing>());
    assert_eq!(cells(&app)[2], t!("jobs.status.cancelled"));
    let cache = app.world().resource::<TranslationCache>();
    assert!(cache.holds("今天天氣很好。"), "what landed was lost");
}

fn english(sentence: &str) -> super::Landed {
    super::Landed::English {
        sentence: sentence.to_owned(),
        english: "landed".to_owned(),
        stored: false,
    }
}

fn cells(app: &bevy_app::App) -> [String; 4] {
    let tasks = app.world().resource::<Tasks>();
    tasks.rows().next().expect("a task is listed").cells()
}

/// A book naming no file of its own still puts down the one before it,
/// so an import running for that one is cancelled.
#[test]
fn a_book_naming_no_file_cancels_the_import_before_it() {
    let mut app = headless_app();
    let (_says, stop) = standing(&mut app);
    let task = app.world().resource::<super::Importing>().task;

    read_text(&mut app, "今天天氣很好。");

    assert!(stop.load(Ordering::Relaxed), "the import was left running");
    assert!(!app.world().resource::<Tasks>().is_running(task));
}

/// Clearing everything while a book's own audio is still landing ends the
/// import first: an answer it sends after the sweep would be one the
/// caches claim with nothing on disk behind it.
#[test]
fn clearing_everything_mid_import_claims_nothing_it_deleted() {
    const TEXT: &str = "今天天氣很好。";
    let (mut app, dir, written) = deposited_app("import-cleared", TEXT, &fixture_clip(1024));
    let (says, stop) = standing(&mut app);

    run_command(&mut app, "cache-clear all");
    confirm(&mut app);
    let heard = [
        says.send(super::Landed::Clip(written)),
        says.send(super::Landed::English {
            sentence: TEXT.to_owned(),
            english: "landed".to_owned(),
            stored: true,
        }),
    ];
    settle(&mut app);

    assert!(
        !app.world().resource::<ClipCache>().holds(TEXT),
        "a clip the clear deleted is claimed"
    );
    assert!(
        !app.world().resource::<TranslationCache>().holds(TEXT),
        "English the clear deleted is claimed"
    );
    assert!(stop.load(Ordering::Relaxed), "the walk was not told");
    assert!(heard.iter().all(Result::is_err), "it is still heard");
    assert!(!app.world().contains_resource::<super::Importing>());
    assert_eq!(cells(&app)[2], t!("jobs.status.cancelled"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What another langdu has spoken since this one opened is this one's too, and
/// the book's own audio does not write over it.
#[test]
fn an_import_leaves_what_another_langdu_has_spoken_since() {
    let dir = temp_dir("import-shared");
    let at = narrated_book(&dir);
    let kept = dir.join("clips");
    let opened =
        || crate::client::cache::ClipCache::on_disk(Some(kept.clone()), "vivian".to_owned());
    let mut app = headless_app();
    app.insert_resource(ClipCache(opened()));
    opened().insert("第一句。".to_owned(), fixture_spoken(&[0.25; 2400]));
    let only = std::fs::read_dir(&kept).expect("the clips").next();
    let theirs = only.expect("their clip").expect("it is read").path();
    let spoken = std::fs::read(&theirs).expect("their clip");

    app.insert_resource(super::Narration { from: Some(at) });
    app.update();
    until_gone::<Importing>(&mut app);

    assert!(app.world().resource::<ClipCache>().holds("第二句。"));
    assert!(std::fs::read(&theirs).expect("their clip") == spoken);
    let _ = std::fs::remove_dir_all(&dir);
}

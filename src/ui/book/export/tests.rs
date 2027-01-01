//! What an export writes, and where it is written to.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;

use crate::client::cache;
use crate::client::fixtures::{fixture_spoken, partials_in};
use crate::epub::read_book;
use crate::reader::{Book, Chapter};
use bevy_app::App;
use bevy_input::keyboard::Key;

use super::{Carried, Exporting, already, beside};
use crate::ui::app::Session;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::queue::tasks::Tasks;
use crate::ui::test_harness::{
    FIXTURE_TRANSLATOR, answer_speech, confirm, fixture_english, fixture_narrator,
    fixture_translations, has_quit, headless_app, headless_session_app, queue_text, read_text,
    run_command, said, settle, temp_dir, translate_text, until_gone, voiced,
};
use crate::ui::voice::cache::ClipCache;
use plurimus::testing::{character, press_key};
use rust_i18n::t;

/// Two sentences, so an export has something to pair and something to
/// count.
const TEXT: &str = "第一句話。第二句話。";

fn book(title: &str) -> Book {
    Book {
        title: title.to_owned(),
        chapters: vec![Chapter::from_text("一句話。".to_owned())],
        ..Book::default()
    }
}

/// An export standing in flight, heard from through the end returned and
/// stopped through the flag.
fn standing(app: &mut App) -> (Sender<Carried>, Arc<AtomicBool>) {
    let world = app.world_mut();
    let (exporting, says, stop) =
        Exporting::standing("somewhere.epub", &mut world.resource_mut::<Tasks>());
    world.insert_resource(exporting);
    (says, stop)
}

/// The whole of it: a text spoken into the cache, written out, and
/// read back as the book it was.
#[test]
fn an_export_writes_the_book_and_the_audio_it_has() {
    let dir = temp_dir("export-writes");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut app = voiced(headless_app());
    queue_text(&mut app, TEXT);
    answer_speech(&mut app);
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    assert!(at.exists(), "the file is there");
    assert!(
        partials_in(&dir).is_empty(),
        "and nothing half written is left beside it"
    );
    let read = read_book(std::fs::File::open(&at).expect("readable")).expect("it reads back");
    assert_eq!(read.chapters.len(), 1);
    assert_eq!(read.chapters[0].text, TEXT);

    let told = said(&app).expect("the reader is told");
    assert!(told.contains("2/2"), "what it carried: {told}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing is asked of a voice here, so what another langdu spoke since this
/// one opened is found by the export or not at all.
#[test]
fn an_export_carries_what_another_langdu_has_spoken_since() {
    let dir = temp_dir("export-shared");
    let at = dir.join("out.epub");
    let opened = || cache::ClipCache::on_disk(Some(dir.join("clips")), "voice".to_owned());
    let mut app = headless_app();
    app.insert_resource(ClipCache(opened()));
    read_text(&mut app, TEXT);
    let mut theirs = opened();
    for sentence in ["第一句話。", "第二句話。"] {
        theirs.insert(sentence.to_owned(), fixture_spoken(&[0.25; 2400]));
    }

    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    let told = said(&app).expect("the reader is told");
    assert!(told.contains("2/2"), "what it carried: {told}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Leaves a real archive to run a conformance checker over, which is
/// the claim no round trip through our own code can make: that what
/// is written is a book another reader is obliged to open. A pasted
/// text, since a book that says nothing about itself is the hardest
/// case, and with the audio a voice really made.
///
/// `java -jar epubcheck.jar target/export.epub`
#[test]
#[ignore = "writes target/export.epub for epubcheck"]
fn one_book_is_written_out_to_check() {
    let dir = temp_dir("export-conforming");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut app = voiced(headless_app());
    queue_text(&mut app, TEXT);
    run_command(&mut app, "translate-chapter");
    // Both jobs, since what a checker has to accept is a book carrying
    // an overlay and a translation at once.
    for _ in 0..PASSES {
        answer_speech(&mut app);
        settle(&mut app);
    }
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    std::fs::copy(&at, "target/export.epub").expect("it copies out");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Enough passes for both jobs to finish, the queue running one at a time.
const PASSES: usize = 4;

/// A sentence nobody has spoken is in the text and out of the overlay,
/// which is what makes a half-read book exportable.
#[test]
fn a_book_nobody_has_spoken_still_exports() {
    let dir = temp_dir("export-silent");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut app = voiced(headless_app());
    queue_text(&mut app, TEXT);
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    let read = read_book(std::fs::File::open(&at).expect("readable")).expect("it reads back");
    assert_eq!(read.chapters[0].text, TEXT);
    let told = said(&app).expect("the reader is told");
    assert!(told.contains("0/2"), "nothing was spoken: {told}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The other half of what an export carries: a translated text is
/// written out with its English, and reading it back gives the
/// sentences it was translated for.
#[test]
fn an_export_writes_the_english_the_cache_holds() {
    let dir = temp_dir("export-english");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut app = voiced(headless_app());
    translate_text(&mut app, TEXT);
    answer_speech(&mut app);
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    let mut read = Vec::new();
    let found = crate::epub::Opened::read(std::fs::File::open(&at).expect("readable"))
        .expect("the book opens")
        .translation(|_| true, |one| read.push((one.sentence, one.english)));

    assert_eq!((found.paired, found.skipped), (2, 0));
    assert_eq!(
        read,
        [
            ("第一句話。".to_owned(), fixture_english("第一句話。")),
            ("第二句話。".to_owned(), fixture_english("第二句話。")),
        ]
    );
    let told = said(&app).expect("the reader is told");
    assert!(told.contains("2 句有譯文"), "what it carried: {told}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What made the English is recorded, so that a reader can see what
/// answered - and what an import would have to match to honour it.
#[test]
fn an_export_records_what_translated() {
    let dir = temp_dir("export-translator");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut app = voiced(headless_app());
    translate_text(&mut app, TEXT);
    answer_speech(&mut app);
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    // Nothing in the archive is compressed, so what it says about
    // itself is in its bytes as it stands.
    let archive = std::fs::read(&at).expect("readable");
    let package = String::from_utf8_lossy(&archive);

    assert!(
        package.contains(&format!(
            "<meta property=\"langdu:translator\">{FIXTURE_TRANSLATOR}</meta>"
        )),
        "the session's translator did not reach the file"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A book nobody translated carries no English and says nothing about
/// what would have made it.
#[test]
fn a_book_nobody_translated_carries_no_english() {
    let dir = temp_dir("export-untranslated");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut app = voiced(headless_app());
    queue_text(&mut app, TEXT);
    answer_speech(&mut app);
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    let found = crate::epub::Opened::read(std::fs::File::open(&at).expect("readable"))
        .expect("the book opens")
        .translation(|_| true, |_| panic!("something was carried"));

    assert_eq!((found.paired, found.skipped), (0, 0));
    let told = said(&app).expect("the reader is told");
    assert!(told.contains("0 句有譯文"), "{told}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An English an earlier session wrote down and this one has not
/// read is carried too, which is what the thread-side read is for: a
/// novel's is thousands of small files, and none of them is opened
/// where the reader pressed the key.
#[test]
fn a_translation_only_the_disk_holds_is_carried() {
    let dir = temp_dir("export-stored-english");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut earlier = fixture_translations(Some(dir.clone()));
    earlier.insert("第一句話。".to_owned(), "The first.".to_owned());

    let mut app = voiced(headless_session_app(
        None,
        Session {
            clips: ClipCache::default(),
            translations: fixture_translations(Some(dir.clone())),
            narrator: fixture_narrator(),
            origin: None,
            equipment: crate::ui::test_harness::fixture_equipment(),
            positions: None,
            narration: None,
            ..crate::ui::test_harness::fixture_session(None)
        },
    ));
    read_text(&mut app, TEXT);
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    let mut read = Vec::new();
    let _ = crate::epub::Opened::read(std::fs::File::open(&at).expect("readable"))
        .expect("the book opens")
        .translation(|_| true, |one| read.push((one.sentence, one.english)));

    assert_eq!(read, [("第一句話。".to_owned(), "The first.".to_owned())]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// One at a time: a novel's export is gigabytes, and two writing at
/// once would be two threads reading one cache directory.
#[test]
fn a_second_export_is_refused_while_one_runs() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TEXT);

    let _says = standing(&mut app);
    run_command(&mut app, "export elsewhere.epub");

    assert_eq!(said(&app), Some(already().as_str()));
}

/// An export has named the cache's files and opens them as it goes, so a
/// clear of either scope waits for it: nothing is forgotten, and nothing
/// is asked.
#[test]
fn a_clear_is_refused_while_an_export_runs() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TEXT);
    answer_speech(&mut app);
    settle(&mut app);
    let _says = standing(&mut app);
    let refusal = t!("cache.exporting");

    press_key(&mut app, character('X'));
    assert_eq!(said(&app), Some(&*refusal));
    assert!(
        app.world().resource::<ClipCache>().holds("第一句話。"),
        "the clear took what the export had named"
    );

    run_command(&mut app, "cache-clear all");
    settle(&mut app);
    assert!(
        !app.world().resource::<Confirm>().is_asking(),
        "clearing everything was offered mid-export"
    );
}

/// The question may be standing when an export begins, so answering it
/// is refused as asking it would have been.
#[test]
fn a_clear_confirmed_mid_export_takes_nothing() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TEXT);
    answer_speech(&mut app);
    settle(&mut app);
    run_command(&mut app, "cache-clear all");
    let _says = standing(&mut app);

    confirm(&mut app);

    assert_eq!(said(&app), Some(&*t!("cache.exporting")));
    assert!(
        app.world().resource::<ClipCache>().holds("第一句話。"),
        "the sweep took what the export had named"
    );
}

/// Where an export is written: beside the file it came from, where the
/// reader would look; else by what the book calls itself, a slash in a
/// site's title naming no directory, and a book calling itself nothing
/// still named.
#[test]
fn an_export_is_named_beside_its_file_or_by_its_title() {
    crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
    for (file, title, written) in [
        (Some("/books/novel.epub"), "小說", "/books/novel.audio.epub"),
        (None, "小說", "小說.audio.epub"),
        (None, "9/11 二十年", "9-11 二十年.audio.epub"),
        (None, "/tmp/../x", "-tmp-..-x.audio.epub"),
        (None, "   ", "未命名.audio.epub"),
    ] {
        assert_eq!(
            beside(file.map(Path::new), &book(title)),
            PathBuf::from(written),
            "{title}"
        );
    }
}

/// The same sentence twice is two spans of the book, and the export
/// answers for both - which is what keeps a sidecar what it claims.
#[test]
fn a_sentence_said_twice_is_answered_for_twice() {
    let dir = temp_dir("export-repeat-english");
    std::fs::create_dir_all(&dir).expect("a directory of our own");
    let at = dir.join("out.epub");

    let mut app = voiced(headless_app());
    translate_text(&mut app, "重複。重複。");
    answer_speech(&mut app);
    run_command(&mut app, &format!("export {}", at.display()));
    until_gone::<Exporting>(&mut app);

    let mut read = Vec::new();
    let _ = crate::epub::Opened::read(std::fs::File::open(&at).expect("readable"))
        .expect("the book opens")
        .translation(|_| true, |one| read.push(one.english));

    assert_eq!(read.len(), 2, "the second occurrence went unanswered");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Leaving stops an export under way, so quitting asks first, and only
/// the answer quits.
#[test]
fn quitting_mid_export_asks_and_confirming_quits() {
    let mut app = headless_app();
    let _says = standing(&mut app);

    run_command(&mut app, "quit");
    settle(&mut app);
    assert!(!has_quit(&app), "it quit without asking");
    assert!(app.world().resource::<Confirm>().is_asking());

    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(has_quit(&app), "confirming did not quit");
}

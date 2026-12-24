//! How far a fetch has got, stopping one, and how much of it is missing.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::super::download::agent_waiting;
use super::super::run::Run;
use super::super::{Fetchable, Fetched, PART, manifest};
use super::server::{Ranges, serve};
use super::{download, payload, published};
use crate::client::fixtures::temp_dir;
use crate::client::paths::DEFAULT_TRANSLATOR;
use crate::client::voice::{KOKORO_WEIGHTS, MODEL_CONFIG, VoiceKind};

/// A file three chunks long and a little more, so that a copy is told of
/// more than once.
fn long() -> Vec<u8> {
    payload().repeat(50)
}

/// The fixture file, said to be as long as [`long`].
fn long_file(url: String) -> manifest::File {
    manifest::File {
        bytes: long().len() as u64,
        ..published(url)
    }
}

/// How far a fetch of `file` into `dir` said it had got.
fn percents(dir: &Path, file: &manifest::File) -> Vec<u8> {
    let mut said = Vec::new();
    let mut say = |did| {
        if let Fetched::Arriving(percent) = did {
            said.push(percent);
        }
    };
    Run::new(dir, file.bytes, &AtomicBool::default(), &mut say)
        .fetch_all([file])
        .expect("a download");
    said
}

/// How far it has got only grows, and is never said to be all of it while
/// what arrived is still to be checked.
#[test]
fn a_download_says_how_far_it_has_got() {
    let (url, _) = serve(long(), Ranges::Honoured);
    let dir = temp_dir("fetch-percent");

    let said = percents(&dir, &long_file(url));

    assert!(said.len() > 1 && said.is_sorted(), "{said:?}");
    assert_eq!(said.last(), Some(&99), "{said:?}");
    let _ = fs::remove_dir_all(dir);
}

/// One that goes on from a part counts what the part holds.
#[test]
fn a_resumed_download_goes_on_from_where_it_had_got() {
    let (url, _) = serve(long(), Ranges::Honoured);
    let dir = temp_dir("fetch-percent-resumed");
    let file = long_file(url);
    let part = file.under(&dir).with_added_extension(PART);
    fs::create_dir_all(dir.join("voice")).expect("the directory");
    fs::write(part, &long()[..long().len() / 2]).expect("half of it");

    let said = percents(&dir, &file);

    assert!(said.iter().all(|percent| *percent >= 50), "{said:?}");
    let _ = fs::remove_dir_all(dir);
}

/// A download stopped part way keeps what had arrived, and the next one
/// asks for the rest.
#[test]
fn a_stopped_download_keeps_its_part_for_the_next() {
    let (url, asked) = serve(long(), Ranges::Honoured);
    let dir = temp_dir("fetch-stopped");
    let file = long_file(url);
    let part = file.under(&dir).with_added_extension(PART);
    let stop = AtomicBool::default();

    let mut say = |_| stop.store(true, Ordering::Relaxed);
    let stopped = Run::new(&dir, file.bytes, &stop, &mut say).fetch_all([&file]);

    assert!(stopped.is_err());
    let held = fs::metadata(&part).expect("the part").len();
    assert!(held > 0 && held < file.bytes, "{held}");
    assert!(!file.under(&dir).exists(), "half a file took the name");
    percents(&dir, &file);
    assert_eq!(fs::read(file.under(&dir)).expect("the file"), long());
    assert_eq!(
        asked.lock().expect("the record").last(),
        Some(&Some(format!("bytes={held}-")))
    );
    let _ = fs::remove_dir_all(dir);
}

/// A server that stops sending part way is given up on, what it had sent
/// kept.
#[test]
fn a_server_gone_silent_is_given_up_on() {
    let (url, _) = serve(long(), Ranges::Silent);
    let dir = temp_dir("fetch-silent");
    let to = dir.join("file.bin");

    let refused = download(&agent_waiting(Duration::from_millis(200)), &url, &to, None);

    assert!(refused.is_err());
    assert!(!to.exists(), "half a file took the name");
    let _ = fs::remove_dir_all(dir);
}

/// What is missing is everything, then all but what a part holds, then
/// nothing; weights rewritten on the way in count as there without the file
/// they came from.
#[test]
fn what_is_missing_leaves_out_what_is_there() {
    let root = temp_dir("fetch-missing");
    let kokoro = Fetchable::Kokoro;
    let whole = kokoro.bytes_missing(&root);
    assert!(whole > 300_000_000, "{whole}");

    let dir = root.join(VoiceKind::Kokoro.default_models());
    fs::create_dir_all(&dir).expect("the directory");
    fs::write(dir.join("config.json.part"), [0; 1000]).expect("a part");
    assert_eq!(kokoro.bytes_missing(&root), whole - 1000);

    let recordings = Fetchable::Recordings;
    let [file] = recordings.contents().files[0] else {
        panic!("the recordings are one file");
    };
    let part = file.under(&root).with_added_extension(PART);
    fs::create_dir_all(part.parent().expect("a directory")).expect("made");
    (fs::File::create(&part).and_then(|part| part.set_len(file.bytes))).expect("a whole part");
    assert!(
        recordings.bytes_missing(&root) > 0,
        "a part is not the file"
    );

    for files in kokoro.contents().files {
        for file in files {
            fs::write(file.under(&root), b"").expect("a file");
        }
    }
    fs::write(dir.join(KOKORO_WEIGHTS), b"").expect("the weights");
    assert_eq!(kokoro.bytes_missing(&root), 0);
    let _ = fs::remove_dir_all(root);
}

/// Every name downloads something, and says how much.
#[test]
fn every_fetch_is_sized() {
    for what in Fetchable::ALL {
        let contents = what.contents();
        let mut files = contents.files.into_iter().flatten();
        assert!(files.all(|file| file.bytes > 0), "{what:?}");
        assert!(contents.bytes() > 0, "{what:?}");
    }
}

/// A piece is known to be there by one file, which is the last fetched, so
/// that a fetch stopped part way never leaves one that looks whole.
#[test]
fn the_file_a_piece_is_known_by_is_fetched_last() {
    let root = temp_dir("fetch-known-by");
    let is_there = |what: Fetchable| match what {
        Fetchable::Qwen3 => {
            VoiceKind::Qwen3.is_fetched_in(&root.join(VoiceKind::Qwen3.default_models()))
        }
        Fetchable::Translator1_7b => {
            let folder = root.join(manifest::TRANSLATOR_1_7B_DIR);
            folder.join(MODEL_CONFIG).is_file()
        }
        _ => root.join(DEFAULT_TRANSLATOR).join(MODEL_CONFIG).is_file(),
    };
    let known_by = [
        Fetchable::Qwen3,
        Fetchable::Translator,
        Fetchable::Translator1_7b,
    ];
    for what in known_by {
        for file in what.contents().files.into_iter().flatten() {
            assert!(!is_there(what), "{what:?} before {}", file.name);
            let to = file.under(&root);
            fs::create_dir_all(to.parent().expect("a directory")).expect("the directory");
            fs::write(to, b"").expect("a file");
        }
        assert!(is_there(what), "{what:?}");
    }
    let _ = fs::remove_dir_all(root);
}

/// A folder the settings name is filled by the fetch that lands there, and
/// one no fetch fills by none.
#[test]
fn a_translators_folder_names_the_fetch_that_fills_it() {
    let in_data = crate::client::paths::in_data;
    let filled_by = |folder: &std::path::Path| Fetchable::translator_in(folder);
    assert_eq!(
        filled_by(&in_data(DEFAULT_TRANSLATOR)),
        Some(Fetchable::Translator)
    );
    assert_eq!(
        filled_by(&in_data(manifest::TRANSLATOR_1_7B_DIR)),
        Some(Fetchable::Translator1_7b)
    );
    assert_eq!(
        filled_by(std::path::Path::new("/elsewhere/qwen3-0.6b")),
        None
    );
}

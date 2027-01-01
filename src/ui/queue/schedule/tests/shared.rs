//! Two langdu programs over one cache directory: what the other has made is
//! taken up rather than made again.

use std::path::{Path, PathBuf};

use super::*;
use crate::client::cache;
use crate::client::fixtures::temp_dir;

fn on_disk(dir: &Path) -> cache::ClipCache {
    cache::ClipCache::on_disk(Some(dir.to_owned()), "voice".to_owned())
}

/// An app whose clips are kept in a directory of its own, and another
/// langdu's cache over the same one, opened when this one's was.
fn shared(name: &str) -> (App, cache::ClipCache, PathBuf) {
    let dir = temp_dir(name);
    let mut app = voiced(headless_app());
    app.insert_resource(ClipCache(on_disk(&dir)));
    let theirs = on_disk(&dir);
    (app, theirs, dir)
}

#[test]
fn what_another_langdu_spoke_is_not_asked_for() {
    let (mut app, mut theirs, dir) = shared("shared-part");
    theirs.insert(FIRST.to_owned(), fixture_spoken(&[0.25]));

    queue_text(&mut app, TWO_SENTENCES);

    assert_eq!(
        speech_double(&app).asked_for(),
        Some(vec!["你好世界。".to_owned()])
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The chapter is done on the frame it is found, whichever langdu spoke it.
#[test]
fn a_chapter_another_langdu_spoke_is_done_without_a_pass() {
    let (mut app, mut theirs, dir) = shared("shared-whole");
    for sentence in sentences_of(FOUR_SENTENCES) {
        theirs.insert(sentence, fixture_spoken(&[0.25]));
    }

    queue_text(&mut app, FOUR_SENTENCES);

    assert!(speech_double(&app).asked().is_none(), "it was spoken again");
    let jobs = app.world().resource::<Jobs>();
    assert_eq!(jobs.rows()[0].status(), JobStatus::Done);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What counts progress against the cache is rebuilt when it is marked
/// changed, so looking and finding nothing must not mark it.
#[test]
fn a_look_that_finds_nothing_leaves_the_cache_unmarked() {
    let (mut app, _theirs, dir) = shared("shared-nothing");
    settle(&mut app);
    let before = touched::<ClipCache>(&app);

    queue_text(&mut app, TWO_SENTENCES);

    assert!(speech_double(&app).asked().is_some(), "nothing was asked");
    assert_eq!(touched::<ClipCache>(&app), before);
    let _ = std::fs::remove_dir_all(&dir);
}

//! What the cache claims of itself, over a directory named after the
//! process so that a run needs no environment and leaves nothing behind.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::{ClipCache, IN_MEMORY};
use crate::client::fixtures::{fixture_spoken, fixture_tone, set_time, temp_dir};

/// A pitch a voice would reach, for a clip a test wants to recognise.
const VOICED: f32 = 440.0;

#[test]
fn a_kept_sentence_comes_back_at_the_scale_it_went_in() {
    let mut cache = ClipCache::default();

    cache.insert("你好".to_owned(), fixture_spoken(&[0.0, 0.5, -0.5, 1.0]));
    let clip = cache.get("你好").expect("it was kept");

    assert_eq!(clip.sample_rate, 24_000);
    for (heard, said) in clip.samples.iter().zip([0.0, 0.5, -0.5, 1.0]) {
        assert!((heard - said).abs() < 1e-4, "{heard} is not {said}");
    }
}

/// One sentence written by an earlier cache, and the later cache that
/// finds it: what reopening a text sees.
pub(super) fn reopened(name: &str, sentence: &str, samples: &[f32]) -> (PathBuf, ClipCache) {
    let dir = temp_dir(name);
    let mut earlier = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
    earlier.insert(sentence.to_owned(), fixture_spoken(samples));
    (
        dir.clone(),
        ClipCache::on_disk(Some(dir), "vivian".to_owned()),
    )
}

/// The reason the disk half exists: a later session finds what an
/// earlier one said, without a voice behind it at all.
#[test]
fn a_later_session_finds_what_an_earlier_one_said() {
    let said = fixture_tone(2400, VOICED);
    let (dir, mut later) = reopened("later-session", "你好", &said);

    assert!(later.holds("你好"), "the clip did not outlive the session");
    let clip = later.get("你好").expect("it is on disk");

    assert_eq!(clip.sample_rate, 24_000);
    assert_eq!(clip.samples.len(), said.len());
    // The codec is lossy, so what comes back is the sound rather than
    // the samples: what this rules out is silence, and another clip.
    assert!(
        (loudness(&clip.samples) - loudness(&said)).abs() < loudness(&said) / 4.0,
        "what came back is not what was said"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// How loud a passage is, which is what survives an encoding.
fn loudness(samples: &[f32]) -> f32 {
    let total: f32 = samples.iter().map(|sample| sample * sample).sum();
    (total / samples.len() as f32).sqrt()
}

/// Another voice reading the same words is another clip.
#[test]
fn a_different_voice_does_not_answer_for_the_same_words() {
    let (dir, _) = reopened("other-voice", "你好", &[0.25]);

    let ryan = ClipCache::on_disk(Some(dir.clone()), "ryan".to_owned());

    assert!(!ryan.holds("你好"), "one voice answered for another");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An interrupted write leaves a file that is not a clip. Reading it
/// must cost a synthesis rather than the reader's session.
#[test]
fn a_file_that_is_not_a_clip_leaves_the_sentence_unspoken() {
    let (dir, mut later) = reopened("truncated", "你好", &[0.25, -0.25]);
    let at = later.file_for("你好").expect("it is kept on disk");
    std::fs::write(&at, b"not a wav at all").expect("the file is writable");

    assert!(later.get("你好").is_none(), "a broken file was believed");
    assert!(!later.holds("你好"), "it is held but cannot be got");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The other half of an interrupted write: a header that reads, over
/// samples that stop halfway through one.
#[test]
fn a_clip_cut_off_mid_sample_leaves_it_unspoken_too() {
    let (dir, mut later) = reopened("cut-off", "你好", &[0.25, -0.25, 0.5]);
    let at = later.file_for("你好").expect("it is kept on disk");
    let whole = std::fs::read(&at).expect("it was written");
    std::fs::write(&at, &whole[..whole.len() - 3]).expect("the file is writable");

    assert!(later.get("你好").is_none(), "half a clip was believed");
    assert!(!later.holds("你好"), "it is held but cannot be got");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_directory_nothing_is_written() {
    let mut cache = ClipCache::default();

    cache.insert("你好".to_owned(), fixture_spoken(&[0.25]));

    assert!(cache.holds("你好"), "the session forgot it too");
    assert!(cache.file_for("你好").is_none(), "it named a file anyway");
}

/// Reading ahead walks a whole text, so what it keeps in memory is bounded
/// while the disk keeps the rest.
#[test]
fn only_so_many_clips_are_held_in_memory() {
    let dir = temp_dir("bounded");
    let mut cache = ClipCache::on_disk(Some(dir.clone()), "voice".to_owned());

    for sentence in 0..IN_MEMORY + 8 {
        cache.insert(format!("第{sentence}句"), fixture_spoken(&[0.25]));
    }

    assert_eq!(cache.clips.len(), IN_MEMORY);
    assert!(
        cache.holds("第0句"),
        "the oldest was lost from the disk too"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// With no disk, memory is all there is, so nothing spoken is let go: the
/// oldest is packed away, and unpacked when it is asked for.
#[test]
fn every_clip_is_held_with_no_disk_behind_them() {
    let mut cache = ClipCache::default();

    for sentence in 0..IN_MEMORY + 8 {
        cache.insert(format!("第{sentence}句"), fixture_spoken(&[0.25; 4]));
    }

    assert_eq!((cache.clips.len(), cache.packed.len()), (IN_MEMORY, 8));
    assert!(cache.holds("第0句"), "the oldest was let go");
    assert!(cache.locate("第0句").is_some(), "no export finds it");
    let clip = cache.get("第0句").expect("it is unpacked");
    assert_eq!(clip.samples.len(), 4);
    assert_eq!((cache.clips.len(), cache.packed.len()), (IN_MEMORY, 8));
    cache.forget("第1句");
    assert!(!cache.holds("第1句"), "a packed clip was not forgotten");
}

/// A directory that refuses the clips is no disk behind them: a clip let go
/// that never reached it would be asked for again.
#[test]
fn every_clip_is_held_when_the_disk_refuses_them() {
    let dir = temp_dir("refusing");
    std::fs::write(&dir, b"a file, not a directory").expect("a file");
    let mut cache = ClipCache::on_disk(Some(dir.join("clips")), "voice".to_owned());

    for sentence in 0..IN_MEMORY + 8 {
        cache.insert(format!("第{sentence}句"), fixture_spoken(&[0.25]));
    }

    assert!(
        cache.holds("第0句"),
        "a clip that reached no disk was let go"
    );
    assert_eq!((cache.clips.len(), cache.packed.len()), (IN_MEMORY, 8));
    let _ = std::fs::remove_file(dir);
}

/// A write killed part way through leaves a file under no clip's name.
/// An import copies a book's worth of them, so it is long enough to be
/// interrupted, and nothing else ever reads that directory.
#[test]
fn a_later_session_sweeps_what_an_interrupted_write_left() {
    let (dir, _) = reopened("sweep-partial", "你好", &[0.25]);
    let abandoned = dir.join("0123456789abcdef.partial");
    std::fs::write(&abandoned, b"half a clip").expect("the directory is writable");
    set_time(&abandoned, SystemTime::now() - Duration::from_hours(2));

    let later = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());

    assert!(!abandoned.exists(), "a partial write was left behind");
    assert!(later.holds("你好"), "it swept a whole clip too");
    let _ = std::fs::remove_dir_all(&dir);
}

/// One written moments ago may be another langdu's, which renames it once it
/// is whole. A clock set back since leaves one from a time to come.
#[test]
fn a_later_session_leaves_what_may_still_be_being_written() {
    let (dir, _) = reopened("sweep-fresh", "你好", &[0.25]);
    let fresh = dir.join("0123456789abcdef.partial");
    let ahead = dir.join("fedcba9876543210.partial");
    for partial in [&fresh, &ahead] {
        std::fs::write(partial, b"half a clip").expect("the directory is writable");
    }
    set_time(&ahead, SystemTime::now() + Duration::from_hours(2));

    let _later = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());

    assert!(fresh.exists(), "a clip being written was deleted");
    assert!(ahead.exists(), "one dated ahead was deleted");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The reason forgetting exists: a clip that sounded wrong stops being
/// the answer, in this session and in every later one.
#[test]
fn a_forgotten_sentence_stays_forgotten_in_a_later_session() {
    let (dir, mut later) = reopened("forgotten", "你好", &[0.25, -0.25]);

    later.forget("你好");

    assert!(!later.holds("你好"), "it was forgotten in name only");
    let after = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
    assert!(!after.holds("你好"), "the file outlived the forgetting");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A text cleared here is cleared of what another langdu made of it since.
#[test]
fn a_forgotten_sentence_takes_another_session_s_clip_with_it() {
    let (dir, mut ours) = reopened("forgotten-theirs", "你好", &[0.25]);
    let mut theirs = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
    theirs.insert("再見".to_owned(), fixture_spoken(&[0.5]));
    assert!(!ours.holds("再見"), "it was written after ours opened");

    ours.forget("再見");

    let after = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
    assert!(!after.holds("再見"), "the other session's clip was left");
    assert!(after.holds("你好"), "it took another sentence's too");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Forgetting is what lets a sentence be spoken again, so what comes
/// back afterwards must be the new reading rather than the old one.
#[test]
fn a_forgotten_sentence_is_said_afresh() {
    let mut cache = ClipCache::default();
    cache.insert("你好".to_owned(), fixture_spoken(&[0.25]));

    cache.forget("你好");
    cache.insert("你好".to_owned(), fixture_spoken(&[-0.5]));

    let clip = cache.get("你好").expect("it was said again");
    assert!((clip.samples[0] + 0.5).abs() < 1e-4, "{:?}", clip.samples);
}

#[test]
fn forgetting_what_was_never_said_changes_nothing() {
    let mut cache = ClipCache::default();
    cache.insert("你好".to_owned(), fixture_spoken(&[0.25]));

    cache.forget("再見");

    assert!(cache.holds("你好"), "it forgot the wrong sentence");
}

/// A file is named by a hash, so nothing can say which voice it answers
/// for: clearing the cache clears the directory.
#[test]
fn forgetting_everything_takes_another_voice_with_it() {
    let (dir, mut vivian) = reopened("forget-all", "你好", &[0.25]);
    let mut ryan = ClipCache::on_disk(Some(dir.clone()), "ryan".to_owned());
    ryan.insert("你好".to_owned(), fixture_spoken(&[0.5]));

    vivian.forget_all();

    assert!(!vivian.holds("你好"));
    let after = ClipCache::on_disk(Some(dir.clone()), "ryan".to_owned());
    assert!(!after.holds("你好"), "another voice's clip was left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The directory is the reader's, not ours alone, so what we did not
/// name is not ours to delete.
#[test]
fn forgetting_everything_leaves_a_file_it_did_not_name() {
    let (dir, mut cache) = reopened("forget-all-foreign", "你好", &[0.25]);
    let foreign = dir.join("notes.txt");
    std::fs::write(&foreign, b"not ours").expect("the directory is writable");

    cache.forget_all();

    assert!(foreign.exists(), "a file we never wrote was deleted");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn forgetting_everything_without_a_directory_still_forgets() {
    let mut cache = ClipCache::default();
    cache.insert("你好".to_owned(), fixture_spoken(&[0.25]));

    cache.forget_all();

    assert!(!cache.holds("你好"));
}

#[test]
fn a_sentence_never_spoken_is_not_held() {
    let mut cache = ClipCache::default();

    assert!(!cache.holds("你好"));
    assert!(cache.get("你好").is_none());
}

/// A sample by another voice is kept on disk under that voice alone: the
/// voice in use does not hold it, and switching to the other voice does.
#[test]
fn a_clip_kept_as_another_voice_is_that_voice_s() {
    let dir = crate::client::fixtures::temp_dir("cache-as");
    let mut clips = ClipCache::on_disk(Some(dir.clone()), "vivian".to_owned());
    clips.insert_as(
        "serena",
        "你好。",
        &crate::client::fixtures::fixture_spoken(&[0.25]),
    );

    assert!(!clips.holds("你好。"));
    assert!(clips.get_as("vivian", "你好。").is_none());
    assert!(clips.get_as("serena", "你好。").is_some());
    clips.voice_as("serena".to_owned());
    assert!(clips.holds("你好。"));
    let _ = std::fs::remove_dir_all(dir);
}

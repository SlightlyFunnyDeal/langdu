use crate::common::clip::opus;
use crate::common::saved::anki::Card;
use crate::common::saved::{SavedWord, Words};

use super::{export, load, rewrite, store};
use crate::client::cache::ClipCache;
use crate::client::fixtures::{fixture_spoken, fixture_tone, temp_dir};

const SENTENCE: &str = "我們一起去公園。";

pub(super) fn one_word() -> Words {
    let mut words = Words::default();
    words.toggle(SavedWord {
        word: "一起".to_owned(),
        sentence: SENTENCE.to_owned(),
        book: "小說".to_owned(),
        chapter: "第一章".to_owned(),
        origin: String::new(),
        chapter_index: 0,
        offset: 6,
        saved_at: 1_795_000_000,
    });
    words
}

fn card(word: &str) -> Card {
    Card {
        word: word.to_owned(),
        sentence: SENTENCE.to_owned(),
        ..Card::default()
    }
}

#[test]
fn a_list_stored_is_the_list_a_later_session_loads() {
    let dir = temp_dir("words-stored");
    let file = dir.join("kept").join("words.tsv");

    assert_eq!(load(&file).expect("none yet is no error"), Words::default());
    store(&file, &one_word()).expect("it is written");

    assert_eq!(load(&file).expect("it reads"), one_word());
    let left: Vec<_> = std::fs::read_dir(file.parent().expect("it has a folder"))
        .expect("the folder is there")
        .collect();
    assert_eq!(left.len(), 1, "the unfinished file was left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The list keeps the permissions the reader gave it: a private one stays
/// private each time it is written.
#[cfg(unix)]
#[test]
fn a_private_list_stays_private_when_it_is_written() {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("words-mode");
    let file = dir.join("words.tsv");
    store(&file, &Words::default()).expect("it is written");
    std::fs::set_permissions(&file, Permissions::from_mode(0o600)).expect("made private");

    store(&file, &one_word()).expect("it is written again");

    let mode = std::fs::metadata(&file).expect("the file").permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A list that is there and will not read must not come back empty, or the
/// next save would write that emptiness over it.
#[test]
fn a_list_that_cannot_be_read_is_an_error_and_not_an_empty_list() {
    let dir = temp_dir("words-unreadable");
    std::fs::create_dir_all(dir.join("words.tsv")).expect("a folder where the file would be");

    assert!(load(&dir.join("words.tsv")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two readers open at once each hold the list as it was when they
/// started; a change is made to the file as it is now.
#[test]
fn a_change_is_made_to_the_list_the_file_holds_now() {
    let dir = temp_dir("words-rewrite");
    let file = dir.join("words.tsv");
    store(&file, &one_word()).expect("another session's list");

    let (words, was_there) = rewrite(&file, |words| words.remove("公園")).expect("it writes");

    assert!(!was_there);
    assert_eq!(words, one_word(), "the other session's word was lost");
    assert_eq!(load(&file).expect("it reads"), one_word());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_export_copies_the_clips_it_found_and_names_them_in_the_cards() {
    let dir = temp_dir("words-export");
    let mut clips = ClipCache::on_disk(Some(dir.join("cache")), "vivian".to_owned());
    clips.insert(
        SENTENCE.to_owned(),
        fixture_spoken(&fixture_tone(2400, 0.25)),
    );
    let spoken = clips.locate(SENTENCE);
    assert!(spoken.is_some(), "the fixture's clip was not found");
    let to = dir.join("out").join("langdu-words.tsv");

    let exported = export(
        vec![(card("一起"), spoken), (card("公園"), None)],
        &one_word(),
        &to,
    )
    .expect("it is written");

    assert_eq!(exported.with_audio, 1);
    let media = dir.join("out").join("langdu-words-media");
    assert_eq!(exported.media.as_deref(), Some(media.as_path()));
    let copied: Vec<_> = std::fs::read_dir(&media)
        .expect("the media folder is there")
        .map(|entry| {
            entry
                .expect("it lists")
                .file_name()
                .into_string()
                .expect("a plain name")
        })
        .collect();
    assert_eq!(copied.len(), 1);
    assert!(copied[0].starts_with("langdu-"), "{}", copied[0]);
    assert!(opus::is_clip(
        &std::fs::read(media.join(&copied[0])).expect("it reads")
    ));
    let file = std::fs::read_to_string(&to).expect("the text file is there");
    let rows: Vec<&str> = file.lines().filter(|line| !line.starts_with('#')).collect();
    assert!(
        rows[0].contains(&format!("[sound:{}]", copied[0])),
        "{}",
        rows[0]
    );
    assert!(!rows[1].contains("[sound:"), "{}", rows[1]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An export whose clips have nowhere to go is refused, rather than written
/// without them.
#[test]
fn an_export_that_cannot_make_its_folder_is_refused() {
    let dir = temp_dir("words-export-refused");
    let mut clips = ClipCache::on_disk(Some(dir.join("cache")), "vivian".to_owned());
    clips.insert(
        SENTENCE.to_owned(),
        fixture_spoken(&fixture_tone(2400, 0.25)),
    );
    std::fs::write(dir.join("langdu-words-media"), "").expect("a file in its place");
    let to = dir.join("langdu-words.tsv");

    let cards = vec![(card("一起"), clips.locate(SENTENCE))];

    assert!(export(cards, &one_word(), &to).is_err());
    assert!(!to.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_export_with_no_audio_makes_no_folder() {
    let dir = temp_dir("words-export-bare");
    let to = dir.join("langdu-words.tsv");

    let exported = export(vec![(card("一起"), None)], &one_word(), &to).expect("it is written");

    assert_eq!((exported.to, exported.media), (to, None));
    assert!(!dir.join("langdu-words-media").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

//! The English an export carries: a sidecar per translated chapter, named
//! in the package, and the translator recorded where anything was translated.

use crate::epub::write_book;

use super::support::{
    Both, TRANSLATOR, book, chapter, credits, english_of, entries_ending_in, exported_by, file_in,
    narrated,
};

/// The sidecar's own claim: a chapter carries the English it was given,
/// under the ids of the sentences it was given it for.
#[test]
fn a_chapter_carries_the_english_it_was_given() {
    let written = book(vec![chapter("第一章", "第一句。第二句。第三句。")]);

    let archive = exported_by(
        &written,
        Both(
            |_: &str| None,
            |sentence: &str| (sentence != "第二句。").then(|| english_of(sentence)),
        ),
    );

    let sidecar = file_in(&archive, "OEBPS/translation/chapter-001.json");
    assert_eq!(
        sidecar, r#"{"s1":"english of 4 characters","s3":"english of 4 characters"}"#,
        "the sentence nobody answered for is absent, and the order is the chapter's"
    );
}

/// A chapter nobody translated owns no file, the way one nobody spoke owns
/// no overlay.
#[test]
fn a_chapter_nobody_translated_owns_no_file() {
    let written = book(vec![
        chapter("第一章", "第一句。"),
        chapter("第二章", "第二句。"),
    ]);

    let archive = exported_by(
        &written,
        Both(
            |_: &str| None,
            |sentence: &str| (sentence == "第一句。").then(|| english_of(sentence)),
        ),
    );

    assert_eq!(
        entries_ending_in(&archive, "json"),
        ["OEBPS/translation/chapter-001.json"]
    );
}

/// A chapter reaches its own translation through a refinement, which is
/// where a reader looks rather than at a path inside the file.
#[test]
fn a_chapter_names_its_translation_in_the_package() {
    let written = book(vec![chapter("第一章", "第一句。")]);

    let archive = exported_by(
        &written,
        Both(|_: &str| None, |sentence: &str| Some(english_of(sentence))),
    );

    let package = file_in(&archive, "OEBPS/package.opf");
    let named = entries_ending_in(&archive, "json")[0]
        .strip_prefix("OEBPS/")
        .expect("it sits under the package")
        .to_owned();
    let refines = package
        .split("<meta")
        .find(|meta| meta.contains("langdu:translation"))
        .unwrap_or_else(|| panic!("nothing names a translation: {package}"));
    assert!(refines.contains("refines=\"#chapter001\""), "{refines}");
    assert!(
        package.contains(&format!("href=\"{named}\"")),
        "the id it names is not carried: {package}"
    );
}

/// What was translated is counted, so a partly translated export can say
/// so the way a partly narrated one does.
#[test]
fn what_was_translated_is_counted() {
    let written = book(vec![chapter("第一章", "第一句。第二句。第三句。")]);

    let mut bytes = Vec::new();
    let carried = write_book(
        written,
        &credits(),
        Both(
            |_: &str| None,
            |sentence: &str| (sentence == "第一句。").then(|| english_of(sentence)),
        ),
        &mut bytes,
    )
    .expect("written");

    assert_eq!((carried.sentences, carried.narrated), (3, 0));
    assert_eq!(carried.translated, 1);
}

/// What translated is recorded, so that a reader can see what made the
/// English it is being shown.
#[test]
fn the_translator_is_recorded_where_anything_was_translated() {
    let written = book(vec![chapter("第一章", "第一句。")]);

    let archive = exported_by(
        &written,
        Both(|_: &str| None, |sentence: &str| Some(english_of(sentence))),
    );

    let package = file_in(&archive, "OEBPS/package.opf");
    assert!(
        package.contains(&format!(
            "<meta property=\"langdu:translator\">{TRANSLATOR}</meta>"
        )),
        "{package}"
    );
}

/// A book with no English says nothing about what would have made it,
/// which is what keeps a narration-only export what it was.
#[test]
fn a_book_nobody_translated_states_no_translator() {
    let written = book(vec![chapter("第一章", "第一句。")]);

    let package = file_in(&narrated(&written), "OEBPS/package.opf");

    assert!(!package.contains("langdu:translator"), "{package}");
    assert_eq!(
        entries_ending_in(&narrated(&written), "json"),
        [] as [String; 0]
    );
}

/// A sentence occurring twice is two spans of the text, and each wants
/// its English - the way one clip is pointed at twice.
#[test]
fn a_sentence_said_twice_carries_its_english_twice() {
    let written = book(vec![chapter("第一章", "重複。重複。")]);

    let archive = exported_by(
        &written,
        Both(|_: &str| None, |sentence: &str| Some(english_of(sentence))),
    );

    let sidecar = file_in(&archive, "OEBPS/translation/chapter-001.json");
    assert_eq!(
        sidecar, r#"{"s1":"english of 3 characters","s2":"english of 3 characters"}"#,
        "the second occurrence went unanswered"
    );
}

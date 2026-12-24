//! What a start that cannot read its book or its CC-CEDICT does: a window
//! opens without it and says why, a terminal is refused.

use super::*;

/// A start under `--no-cache` naming `book` and `cedict`, neither of which
/// is there.
fn naming_missing(book: bool, cedict: bool) -> TuiSettings {
    let gone = std::env::temp_dir().join("langdu-start-failure-gone");
    TuiSettings {
        book: book.then(|| gone.join("book.epub")),
        settings: Settings {
            dictionary: cedict.then(|| gone.join("cedict.u8")),
            ..Settings::default()
        },
        batch: None,
        no_cache: true,
        settings_file: None,
        unread: Vec::new(),
        system_locale: Locale::En,
    }
}

#[test]
fn a_window_opens_without_what_would_not_read_and_says_why() {
    let (_, loaded, left_out) =
        read_files(&naming_missing(true, true), true).expect("the window opens");
    assert!(loaded.is_none());
    assert_eq!(left_out.len(), 2, "{left_out:?}");
    // A toast is one row.
    assert!(
        left_out.iter().all(|why| !why.contains('\n')),
        "{left_out:?}"
    );
    assert!(left_out[0].contains("cedict.u8"), "{left_out:?}");
    assert!(left_out[1].contains("book.epub"), "{left_out:?}");
}

#[test]
fn a_terminal_is_refused_a_cedict_that_would_not_read() {
    let error = read_files(&naming_missing(false, true), false)
        .err()
        .expect("the start is refused");
    assert!(error.contains("cedict.u8"), "{error}");
    // The reason, and below it how to read the one built in instead.
    assert_eq!(error.lines().count(), 2, "{error}");
}

#[test]
fn a_terminal_is_refused_a_book_that_would_not_read() {
    let error = read_files(&naming_missing(true, false), false)
        .err()
        .expect("the start is refused");
    assert!(error.contains("book.epub"), "{error}");
}

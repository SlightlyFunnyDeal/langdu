//! An open list as the language changes.

use super::*;
use crate::client::settings::{Language, Setting};
use crate::test_process::in_own_process;
use crate::ui::test_harness::{change_setting, fixture_book};

/// Opens the list on `book` and changes the language to English under it,
/// answering with what is on screen before and after. Run in a process of
/// its own, since the locale is one for the whole process.
fn before_and_after(book: Book) -> (String, String) {
    let mut app = headless_book_app(Some(book));
    press_key(&mut app, character('t'));
    settle(&mut app);
    let before = composed_frame(&app);

    change_setting(&mut app, &Setting::Language(Language::En));
    settle(&mut app);
    (before, composed_frame(&app))
}

#[test]
fn a_book_with_no_contents_says_so_in_the_language_picked() {
    let test = "ui::reading::toc::tests::language::\
                a_book_with_no_contents_says_so_in_the_language_picked";
    in_own_process(test, || {
        let (before, after) = before_and_after(fixture_book(&["今天天氣很好。"]));

        assert!(before.contains("沒 有 目 錄"), "{before}");
        assert!(after.contains("no contents"), "{after}");
        assert!(!after.contains("沒 有 目 錄"), "{after}");
    });
}

/// A chapter with no title is numbered in the language picked, beside one
/// whose title is the book's and stays.
#[test]
fn an_untitled_chapter_is_numbered_in_the_language_picked() {
    let test = "ui::reading::toc::tests::language::\
                an_untitled_chapter_is_numbered_in_the_language_picked";
    in_own_process(test, || {
        let mut book = fixture_book(&["今天天氣很好。"; 3]);
        for chapter in &mut book.chapters[1..] {
            chapter.title = None;
        }

        let (before, after) = before_and_after(book);

        for said in ["第1章", "第 2 章", "第 3 章"] {
            assert!(
                before.replace(' ', "").contains(&said.replace(' ', "")),
                "{before}"
            );
        }
        for said in ["第1章", "Chapter 2", "Chapter 3"] {
            assert!(
                after.replace(' ', "").contains(&said.replace(' ', "")),
                "{after}"
            );
        }
    });
}

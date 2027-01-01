//! Reading past the end of a chapter, which is what makes a book one run
//! of pages rather than a shelf of them.

use crate::ui::book::library::Landing;
use crate::ui::book::opened::Opened;
use crate::ui::reading::page::Pages;
use crate::ui::test_harness::{
    answer_speech, fixture_book, focused, headless_book_app, page_index, reading, run_command,
    settle, voiced,
};
use crate::ui::voice::playback::Player;
use crate::ui::voice::transport::Transport;
use plurimus::testing::{character, press_key};

fn opened(app: &bevy_app::App) -> &Opened {
    app.world().resource::<Opened>()
}

#[test]
fn turning_past_the_last_page_opens_the_next_chapter() {
    let mut app = headless_book_app(Some(fixture_book(&["今天天氣很好。", "你好世界。"])));
    settle(&mut app);

    run_command(&mut app, "page-next");
    settle(&mut app);

    assert_eq!(opened(&app).index(), 1);
    assert_eq!(reading(&app).document().text(), "你好世界。");
    assert_eq!(page_index(&app), 0, "it opened at the top");
}

/// Turning back wants the last page of what came before, not its
/// first, which is where a reader who overshot expects to arrive.
#[test]
fn turning_back_off_the_first_page_lands_at_the_end_of_the_chapter_before() {
    let long = "今天天氣很好。你好世界。".repeat(200);
    let mut app = headless_book_app(Some(fixture_book(&[&long, "你好世界。"])));
    settle(&mut app);
    run_command(&mut app, "chapter-next");
    settle(&mut app);

    run_command(&mut app, "page-previous");
    settle(&mut app);

    assert_eq!(opened(&app).index(), 0);
    let last = app.world().resource::<Pages>().count() - 1;
    assert!(last > 0, "the fixture fits one page");
    assert_eq!(page_index(&app), last, "it opened at the top");
    assert!(focused(&app).is_some());
    assert_eq!(*app.world().resource::<Landing>(), Landing::Nothing);
}

#[test]
fn turning_past_either_end_of_the_book_is_refused_by_name() {
    let mut app = headless_book_app(Some(fixture_book(&["今天天氣很好。"])));
    settle(&mut app);

    run_command(&mut app, "page-previous");
    assert_eq!(crate::ui::test_harness::said(&app), Some("已是第一章"));

    run_command(&mut app, "page-next");
    assert_eq!(crate::ui::test_harness::said(&app), Some("已是最後一章"));
}

/// A finished last sentence carries the reading into the next chapter
/// rather than ending it, a novel being one piece.
#[test]
fn the_voice_reads_on_into_the_next_chapter() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        "今天天氣很好。",
        "你好世界。",
    ]))));
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);

    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    settle(&mut app);

    assert_eq!(opened(&app).index(), 1, "it stopped at the boundary");
    assert_eq!(reading(&app).document().text(), "你好世界。");
    assert_eq!(app.world().resource::<Transport>().reading_from(), Some(0));
}

/// A page turned by hand into the next chapter is not a reading
/// crossing one, so nothing is left armed to suppress the stop that a
/// later chapter change owes a voice.
#[test]
fn turning_a_page_into_the_next_chapter_leaves_nothing_armed() {
    let mut app = voiced(headless_book_app(Some(fixture_book(&[
        "今天天氣很好。",
        "你好世界。",
        "我們去公園走走。",
    ]))));
    settle(&mut app);

    run_command(&mut app, "page-next");
    settle(&mut app);
    assert_eq!(*app.world().resource::<Landing>(), Landing::Nothing);

    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);
    run_command(&mut app, "chapter-next");
    settle(&mut app);

    assert_eq!(
        app.world().resource::<Transport>().reading_from(),
        None,
        "the reading carried into a chapter it was not reading"
    );
}

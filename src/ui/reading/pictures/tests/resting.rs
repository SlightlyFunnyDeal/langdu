//! The voice resting on a page that is only a picture.

use std::time::Duration;

use bevy_app::App;
use bevy_input::keyboard::Key;

use super::turning::{
    AFTER, a_picture_between_paragraphs, before, before_a_chapter_opening_on_a_picture,
};
use super::*;
use crate::ui::test_harness::{answer_speech, chapter, focused_span, page_index, voiced};
use crate::ui::voice::drills::Drills;
use crate::ui::voice::playback::{Player, Playing, Progress};
use crate::ui::voice::resting::PICTURE_REST;
use crate::ui::voice::timeline::Spoken;
use crate::ui::voice::transport::Transport;
use plurimus::input::KeyModifiers;
use plurimus::testing::{character, press_key, press_key_with};

/// How long the double's sentences sound.
const SPEECH: Duration = Duration::from_secs(1);

/// The voice reading the last sentence before the picture of `app`, with
/// `keys` pressed first.
fn reading_up_to_the_picture(app: App, keys: &[char]) -> App {
    let mut app = voiced(app);
    for key in keys {
        press_key(&mut app, character(*key));
    }
    for _ in 1..before().matches('。').count() {
        press_key_with(
            &mut app,
            Key::ArrowRight,
            KeyModifiers::none().with_alt(true),
        );
    }
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);
    assert_eq!(page_index(&app), 0, "it does not read before the picture");
    app
}

fn silence(app: &App) -> Duration {
    app.world().resource::<Player>().silence().after
}

/// The page on screen with the sink `position` in.
fn page_at(app: &mut App, position: Duration) -> usize {
    app.world().resource::<Player>().pretend_position(position);
    settle(app);
    page_index(app)
}

fn finish(app: &mut App) {
    app.world().resource::<Player>().pretend_finished();
    settle(app);
    answer_speech(app);
    settle(app);
}

fn transport(app: &App) -> &Transport {
    app.world().resource::<Transport>()
}

#[test]
fn the_voice_turns_to_a_picture_and_rests_on_it_before_reading_on() {
    let mut app = reading_up_to_the_picture(a_picture_between_paragraphs(), &[]);
    assert_eq!(silence(&app), PICTURE_REST);
    assert_eq!(page_at(&mut app, SPEECH / 2), 0);
    assert_eq!(page_at(&mut app, SPEECH), 1, "the picture was passed over");
    assert_eq!(page_at(&mut app, SPEECH + PICTURE_REST), 1);

    finish(&mut app);
    assert_eq!(page_index(&app), 2, "it did not follow the text on");
    assert_eq!(silence(&app), Duration::ZERO, "it rests on no picture");
}

/// Turned past with the box clear, with no picture drawn, and
/// while the sentence loops, which is followed by itself.
#[test]
fn no_picture_is_rested_on_where_none_is_wanted() {
    for setting in [Setting::PicturePause(false), Setting::Pictures(false)] {
        let mut app = a_picture_between_paragraphs();
        change_setting(&mut app, &setting);
        settle(&mut app);
        let mut app = reading_up_to_the_picture(app, &[]);
        assert_eq!(silence(&app), Duration::ZERO, "{setting:?}");
        assert_eq!(page_at(&mut app, SPEECH), 0, "{setting:?}");
    }
    let app = reading_up_to_the_picture(a_picture_between_paragraphs(), &['A']);
    assert_eq!(silence(&app), Duration::ZERO, "a loop");
}

/// The sentence stays up while it is said back, and the picture after.
#[test]
fn a_shadowed_sentence_is_said_back_before_the_picture() {
    let mut app = reading_up_to_the_picture(a_picture_between_paragraphs(), &['S']);
    assert_eq!(silence(&app), SPEECH + PICTURE_REST);
    assert_eq!(page_at(&mut app, SPEECH + SPEECH / 2), 0);
    assert_eq!(page_at(&mut app, SPEECH * 2), 1);
}

#[test]
fn pictures_one_after_another_are_each_rested_on() {
    let before = before();
    let mut chapter = Chapter::from_text(format!("{before}\n{AFTER}"));
    for href in ["two.png", "one.png"] {
        chapter.blocks.insert(1, picture_at(href, before.len() + 1));
    }
    let images = ["one.png", "two.png"].map(|href| carried(href, png(400, 400, RED)));
    let mut app = headless_book_app(Some(Book {
        chapters: vec![chapter],
        images: images.to_vec(),
        ..Book::default()
    }));
    settle(&mut app);
    let mut app = reading_up_to_the_picture(app, &[]);

    assert_eq!(silence(&app), PICTURE_REST * 2);
    assert_eq!(page_at(&mut app, SPEECH), 1);
    assert_eq!(page_at(&mut app, SPEECH + PICTURE_REST), 2);
    finish(&mut app);
    assert_eq!(page_index(&app), 3);
}

/// Space holds the picture where it is, the focus left alone, since a
/// focus moved would turn the page back; a second carries on from there,
/// whatever sentence the focus was left in.
#[test]
fn space_holds_a_picture_and_a_second_carries_on() {
    let mut app = voiced(a_picture_between_paragraphs());
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    let last = before().matches('。').count() - 1;
    for _ in 0..last {
        assert_eq!(silence(&app), Duration::ZERO, "text follows on the page");
        finish(&mut app);
    }
    assert_eq!(transport(&app).reading_from(), Some(last));
    let focus = focused_span(&app);
    assert_eq!(page_at(&mut app, SPEECH), 1);

    press_key(&mut app, character(' '));
    settle(&mut app);
    assert!(transport(&app).is_paused());
    assert_eq!((page_index(&app), focused_span(&app)), (1, focus));

    press_key(&mut app, character(' '));
    settle(&mut app);
    assert!(!transport(&app).is_paused());
    assert_eq!(transport(&app).reading_from(), Some(last));
    assert_eq!(page_index(&app), 1);
}

/// A reader who turned back from it is not turned to it again, and Space
/// means what it does over any text.
#[test]
fn a_page_the_reader_turned_to_is_theirs_through_a_rest() {
    let mut app = reading_up_to_the_picture(a_picture_between_paragraphs(), &[]);
    assert_eq!(page_at(&mut app, SPEECH), 1);
    press_key(&mut app, Key::PageUp);
    settle(&mut app);
    assert_eq!(page_at(&mut app, SPEECH * 2), 0);
    let turned_to = focused_span(&app);

    press_key(&mut app, character(' '));
    settle(&mut app);
    assert!(transport(&app).is_paused());
    assert_ne!(
        focused_span(&app),
        turned_to,
        "the spoken word was not found"
    );
}

/// A chapter of one sentence, one that is only a picture, and one of
/// `AFTER`.
fn around_a_plate() -> App {
    opened(vec![
        Chapter::from_text("前面一章。".to_owned()),
        chapter_with("", "plate.png"),
        Chapter::from_text(AFTER.to_owned()),
    ])
}

/// A book of `chapters`, carrying the plate they show.
fn opened(chapters: Vec<Chapter>) -> App {
    let mut app = headless_book_app(Some(Book {
        chapters,
        ..book_showing(png(400, 400, RED))
    }));
    settle(&mut app);
    app
}

/// The voice at the end of the first chapter of `app`, reading on.
fn read_on_from_the_first_chapter(app: App) -> App {
    let mut app = voiced(app);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    finish(&mut app);
    app
}

fn lead(app: &App) -> Duration {
    app.world().resource::<Player>().silence().before
}

/// A plate in a chapter of its own is rested on as any other picture is,
/// and the voice reads on into the chapter after it. Even while a sentence
/// loops, there being none here to go over again.
#[test]
fn a_chapter_that_is_only_a_picture_does_not_stop_the_voice() {
    let mut app = read_on_from_the_first_chapter(around_a_plate());
    assert_eq!((chapter(&app), lead(&app)), (1, PICTURE_REST));
    press_key(&mut app, character('A'));
    assert!(app.world().resource::<Drills>().is_looping());
    assert_eq!(page_at(&mut app, PICTURE_REST), 0);
    assert_eq!(chapter(&app), 1, "it went on by itself");

    finish(&mut app);
    assert_eq!(chapter(&app), 2);
    assert_eq!(transport(&app).reading_from(), Some(0));
    assert_eq!(lead(&app), Duration::ZERO);
    let playing = app.world().resource::<Playing>();
    assert!(playing.span().is_some(), "the text after it is not read");
}

#[test]
fn a_chapter_that_is_only_a_picture_is_read_straight_past_with_the_box_clear() {
    let mut app = around_a_plate();
    change_setting(&mut app, &Setting::PicturePause(false));
    let mut app = read_on_from_the_first_chapter(app);
    settle(&mut app);

    assert_eq!(chapter(&app), 2);
    assert_eq!(transport(&app).reading_from(), Some(0));
}

/// Space holds the plate, the voice goes on from there, and Alt+→ skips it,
/// with no text on the page for any of them.
#[test]
fn the_voice_is_held_and_moved_on_a_chapter_that_is_only_a_picture() {
    let mut app = read_on_from_the_first_chapter(around_a_plate());
    press_key(&mut app, character(' '));
    settle(&mut app);
    assert!(transport(&app).is_paused());

    press_key(&mut app, character(' '));
    settle(&mut app);
    assert!(!transport(&app).is_paused());
    assert_eq!(chapter(&app), 1);

    // Again from the top of its rest, which carries a held one on.
    press_key(&mut app, character(' '));
    let plays = app.world().resource::<Player>().plays();
    press_key(&mut app, character('a'));
    settle(&mut app);
    assert_eq!(app.world().resource::<Player>().plays(), plays + 1);
    assert_eq!((chapter(&app), lead(&app)), (1, PICTURE_REST));

    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    settle(&mut app);
    assert_eq!(chapter(&app), 2);
    assert_eq!(transport(&app).reading_from(), Some(0));
}

/// Held while its first sentence is still being made, a chapter keeps the
/// picture it opens on, and rests on it once carried on. A focus moved
/// meanwhile says where to begin instead.
#[test]
fn a_picture_waited_on_is_still_rested_on_after_a_hold() {
    for is_moved in [false, true] {
        let mut app = voiced(before_a_chapter_opening_on_a_picture());
        press_key(&mut app, character(' '));
        answer_speech(&mut app);
        app.world().resource::<Player>().pretend_finished();
        settle(&mut app);
        press_key(&mut app, character(' '));
        settle(&mut app);
        assert_eq!((chapter(&app), page_index(&app)), (1, 0));
        if is_moved {
            press_key(&mut app, Key::ArrowRight);
            press_key(&mut app, Key::ArrowRight);
        }
        press_key(&mut app, character(' '));
        answer_speech(&mut app);
        settle(&mut app);

        let wanted = if is_moved {
            Duration::ZERO
        } else {
            PICTURE_REST
        };
        assert_eq!(lead(&app), wanted, "moved: {is_moved}");
    }
}

#[test]
fn a_book_ending_on_a_picture_ends_the_reading_after_it() {
    let mut app = read_on_from_the_first_chapter(opened(vec![
        Chapter::from_text("前面一章。".to_owned()),
        chapter_with("", "plate.png"),
    ]));
    assert!(transport(&app).is_reading());

    finish(&mut app);
    assert!(!transport(&app).is_reading());
}

/// Back past a plate, the voice goes to the last words before it, and
/// where there are none it stays with the sentence it is reading.
#[test]
fn a_step_back_passes_over_a_chapter_that_is_only_a_picture() {
    for is_rested_on in [true, false] {
        let mut app = read_on_from_the_first_chapter(around_a_plate());
        finish(&mut app);
        assert_eq!(chapter(&app), 2);
        change_setting(&mut app, &Setting::PicturePause(is_rested_on));
        press_key_with(
            &mut app,
            Key::ArrowLeft,
            KeyModifiers::none().with_alt(true),
        );
        settle(&mut app);
        assert_eq!(chapter(&app), 0);
        assert_eq!(transport(&app).reading_from(), Some(0));
    }

    let mut app = voiced(opened(vec![
        chapter_with("", "plate.png"),
        Chapter::from_text(AFTER.to_owned()),
    ]));
    run_command(&mut app, "chapter-next");
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    press_key_with(
        &mut app,
        Key::ArrowLeft,
        KeyModifiers::none().with_alt(true),
    );
    settle(&mut app);
    assert_eq!(chapter(&app), 1);
    assert!(app.world().resource::<Playing>().span().is_some());
}

/// The picture is on screen while the first sentence is waited for, and for
/// its rest once it is there; the words are marked from where they sound.
#[test]
fn a_picture_a_chapter_opens_on_is_rested_on_before_its_text() {
    let mut app = voiced(before_a_chapter_opening_on_a_picture());
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    app.world().resource::<Player>().pretend_finished();
    settle(&mut app);
    assert_eq!((chapter(&app), page_index(&app)), (1, 0), "waited for");
    answer_speech(&mut app);

    assert_eq!(lead(&app), PICTURE_REST);
    assert_eq!(page_at(&mut app, PICTURE_REST / 2), 0);
    assert_eq!(page_at(&mut app, PICTURE_REST), 1);
    let spoken = |app: &App| app.world().resource::<Spoken>().word().cloned();
    let first = spoken(&app).expect("a word");
    page_at(&mut app, PICTURE_REST + SPEECH / 2);
    assert_ne!(
        spoken(&app),
        Some(first.clone()),
        "the lead was not counted"
    );

    // Carrying on from a word counts it too.
    press_key(&mut app, character(' '));
    settle(&mut app);
    while focused_span(&app).as_ref() != Some(&first) {
        press_key(&mut app, Key::ArrowLeft);
    }
    press_key(&mut app, character(' '));
    let progress = app.world().resource::<Progress>().reached();
    assert_eq!(progress, PICTURE_REST);
}

/// Alt+→ is how a reader skips ahead, a picture among it.
#[test]
fn a_step_into_a_chapter_opening_on_a_picture_goes_to_its_text() {
    let mut app = voiced(before_a_chapter_opening_on_a_picture());
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    press_key_with(
        &mut app,
        Key::ArrowRight,
        KeyModifiers::none().with_alt(true),
    );
    settle(&mut app);
    assert_eq!((chapter(&app), page_index(&app)), (1, 1), "waited for");
    answer_speech(&mut app);
    settle(&mut app);

    assert_eq!((chapter(&app), page_index(&app)), (1, 1));
    assert_eq!(lead(&app), Duration::ZERO);
}

/// A dictionary changed under a voice reads the open text again, which is
/// no arrival: the page stays with the voice rather than going back to the
/// picture the chapter opened on.
#[test]
fn a_text_read_again_leaves_the_voice_its_page() {
    let mut app = voiced(before_a_chapter_opening_on_a_picture());
    run_command(&mut app, "chapter-next");
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    settle(&mut app);
    assert_eq!(page_index(&app), 1);

    let reader = crate::client::fixtures::fixture_reader();
    app.world_mut()
        .resource_mut::<crate::ui::reading::state::Reading>()
        .reread(reader);
    settle(&mut app);

    assert_eq!(page_index(&app), 1);
}

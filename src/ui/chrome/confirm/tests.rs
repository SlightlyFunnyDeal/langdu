//! The dialog's own keys and buttons, and each question it is asked.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy_app::App;
use bevy_ecs::prelude::{Entity, With};
use bevy_input::keyboard::Key;
use plurimus::widget::UiArea;

use super::{Confirm, ConfirmButton, ConfirmRoot};
use crate::ui::chrome::keys::Holder;
use crate::ui::chrome::layout::fixed;
use crate::ui::queue::jobs::Jobs;
use crate::ui::test_harness::{
    LAST_CELL, answer_speech, has_quit, headless_app, holder, is_asking, jobs_screen, queue_text,
    read_text, resize, run_command, settle, symbol_at, voiced,
};
use crate::ui::voice::cache::ClipCache;
use crate::ui::voice::transport::Transport;
use plurimus::testing::{character, click, composed_frame, press_key};

const TWO_SENTENCES: &str = "今天天氣很好。你好世界。";
const FIRST: &str = "今天天氣很好。";

/// How often the text is repeated, and how many lines down the card is
/// opened, for the card to stand where the dialog does.
const CARD_UNDER_THE_DIALOG: (usize, usize) = (80, 13);

/// A line of the card for 今天, which stands clear of the dialog.
const CARD_LINE: &str = "1. today";

/// What the card's border is drawn in, which the dialog's own blank cells
/// hold none of.
const CARD_BORDER: &[char] = &['─', '│', '┌', '┐', '└', '┘'];

fn focused(app: &App) -> Option<Entity> {
    app.world().resource::<bevy_input_focus::InputFocus>().get()
}

fn button(app: &mut App, which: ConfirmButton) -> (Entity, UiArea) {
    let world = app.world_mut();
    let mut buttons = world.query::<(Entity, &ConfirmButton, &UiArea)>();
    buttons
        .iter(world)
        .find(|(_, button, _)| **button == which)
        .map(|(entity, _, area)| (entity, *area))
        .expect("the dialog has both buttons")
}

/// A reader with both sentences of a text spoken for.
fn spoken() -> App {
    let mut app = voiced(headless_app());
    queue_text(&mut app, TWO_SENTENCES);
    answer_speech(&mut app);
    answer_speech(&mut app);
    settle(&mut app);
    app
}

/// Asks to clear everything, and lets the dialog take the keyboard.
fn asked_to_clear_all() -> App {
    let mut app = spoken();
    run_command(&mut app, "cache-clear all");
    settle(&mut app);
    app
}

/// What the cells inside the dialog's border hold, row after row.
pub fn inside_the_dialog(app: &mut App) -> String {
    let world = app.world_mut();
    let mut roots = world.query_filtered::<&UiArea, With<ConfirmRoot>>();
    let area = fixed(*roots.single(world).expect("the dialog is up"));
    let mut cells = String::new();
    for y in area.y + 1..area.bottom() - 1 {
        for x in area.x + 1..area.right() - 1 {
            cells.push_str(symbol_at(app, x, y));
        }
    }
    cells
}

fn holds_first(app: &App) -> bool {
    app.world().resource::<ClipCache>().holds(FIRST)
}

#[test]
fn the_dialog_says_what_it_asks_and_holds_the_keyboard() {
    let mut app = asked_to_clear_all();

    let frame = composed_frame(&app);
    assert!(frame.contains("清 除 全 部 快 取"), "{frame}");
    assert!(frame.contains("[ 取 消"), "{frame}");
    assert!(frame.contains("[ 全 部 清 除"), "{frame}");
    assert_eq!(holder(&mut app), Holder::Confirm);
    assert!(holds_first(&app), "it cleared before it was answered");
}

/// A question longer than the dialog is wide wraps inside its padding, so
/// no line loses its end.
#[test]
fn a_long_question_is_shown_whole() {
    let mut app = headless_app();
    let question = "audio-cmn's recordings, which the card plays its word from";

    let mut confirm = app.world_mut().resource_mut::<Confirm>();
    confirm.ask("Download", question, "Download", |_| ());
    settle(&mut app);

    let frame = composed_frame(&app);
    for word in question.split(' ') {
        assert!(frame.contains(word), "{word}: {frame}");
    }
}

#[test]
fn escape_cancels_and_gives_the_keyboard_back() {
    let mut app = asked_to_clear_all();

    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert!(!is_asking(&app));
    assert!(holds_first(&app), "cancelling cleared");
    assert_eq!(holder(&mut app), Holder::Reader);
}

/// Asked over the word's card, the dialog covers it.
#[test]
fn a_question_covers_the_word_card() {
    let mut app = voiced(headless_app());
    queue_text(&mut app, &TWO_SENTENCES.repeat(CARD_UNDER_THE_DIALOG.0));
    answer_speech(&mut app);
    for _ in 0..CARD_UNDER_THE_DIALOG.1 {
        press_key(&mut app, Key::ArrowDown);
    }
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(composed_frame(&app).contains(CARD_LINE));

    press_key(&mut app, character('X'));
    press_key(&mut app, character('X'));
    settle(&mut app);
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(frame.contains("清 除 全 部 快 取"), "{frame}");
    assert!(frame.contains(CARD_LINE), "the card closed: {frame}");
    assert!(
        !inside_the_dialog(&mut app).contains(CARD_BORDER),
        "the card shows through: {frame}"
    );
}

/// A question is answered, not walked away from: a click outside the
/// dialog leaves it asking, and holding the keyboard.
#[test]
fn a_click_outside_leaves_it_asking() {
    let mut app = asked_to_clear_all();

    click(&mut app, LAST_CELL.0, LAST_CELL.1);
    settle(&mut app);

    assert!(is_asking(&app));
    assert!(composed_frame(&app).contains("清 除 全 部 快 取"));
    assert_eq!(holder(&mut app), Holder::Confirm);
}

/// Clearing everything cannot be undone, so the keyboard opens on the
/// cancel button: a reflexive Enter clears nothing.
#[test]
fn enter_on_a_destructive_question_cancels_it() {
    let mut app = asked_to_clear_all();
    let (cancel, _) = button(&mut app, ConfirmButton::Cancel);
    assert_eq!(focused(&app), Some(cancel));

    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(!is_asking(&app));
    assert!(holds_first(&app), "Enter cleared everything");
    assert_eq!(holder(&mut app), Holder::Reader);
}

/// Tab and the arrows move between the two buttons, and Enter answers
/// with whichever holds the keyboard.
#[test]
fn moving_to_the_primary_and_choosing_it_does_what_was_asked() {
    let mut app = asked_to_clear_all();
    let (cancel, _) = button(&mut app, ConfirmButton::Cancel);
    let (primary, _) = button(&mut app, ConfirmButton::Primary);

    press_key(&mut app, Key::Tab);
    assert_eq!(focused(&app), Some(primary), "Tab did not move");
    press_key(&mut app, Key::ArrowRight);
    assert_eq!(focused(&app), Some(cancel), "an arrow did not move");
    press_key(&mut app, Key::ArrowLeft);
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(!is_asking(&app));
    assert!(!holds_first(&app), "confirming left the cache");
    assert_eq!(holder(&mut app), Holder::Reader);
}

/// A question that destroys nothing opens on its primary, so Enter does
/// what was asked for.
#[test]
fn a_question_that_destroys_nothing_opens_on_its_primary() {
    let mut app = asked_to_clear_all();
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    app.world_mut().resource_mut::<Confirm>().ask(
        "other",
        "other",
        "other",
        |_: &mut bevy_ecs::prelude::World| {},
    );
    settle(&mut app);
    settle(&mut app);

    let (primary, _) = button(&mut app, ConfirmButton::Primary);
    assert_eq!(focused(&app), Some(primary));
}

#[test]
fn a_click_on_a_button_answers_with_it() {
    let mut app = asked_to_clear_all();
    let primary = fixed(button(&mut app, ConfirmButton::Primary).1);

    click(&mut app, primary.x + 1, primary.y);
    settle(&mut app);

    assert!(!is_asking(&app));
    assert!(!holds_first(&app), "the click did not answer");
}

/// A second press puts the question rather than taking everything.
#[test]
fn a_second_clear_asks_rather_than_clears() {
    let mut app = spoken();
    press_key(&mut app, character('X'));
    assert!(!is_asking(&app), "the first press asked");

    press_key(&mut app, character('X'));

    assert!(is_asking(&app));
}

#[test]
fn cancelling_the_job_being_read_aloud_asks_first() {
    let mut app = voiced(headless_app());
    read_text(&mut app, TWO_SENTENCES);
    press_key(&mut app, character(' '));
    answer_speech(&mut app);
    jobs_screen(&mut app);

    run_command(&mut app, "job-cancel");
    settle(&mut app);
    assert!(is_asking(&app));
    assert!(app.world().resource::<Transport>().is_reading());

    press_key(&mut app, Key::Escape);
    settle(&mut app);
    assert!(
        app.world().resource::<Transport>().is_reading(),
        "cancel stopped it"
    );
    assert!(!app.world().resource::<Jobs>().rows().is_empty());
    assert_eq!(holder(&mut app), Holder::Jobs);

    run_command(&mut app, "job-cancel");
    settle(&mut app);
    press_key(&mut app, Key::Enter);
    settle(&mut app);
    assert!(!app.world().resource::<Transport>().is_reading());
}

/// A dialog over the page asks over nothing else: the keys beneath it are
/// not the reader's while it stands.
#[test]
fn the_readers_keys_do_not_reach_under_it() {
    let mut app = asked_to_clear_all();

    press_key(&mut app, character('q'));

    assert!(!has_quit(&app), "q quit from under the dialog");
}

/// A key that reaches every holder can ask again under a question still
/// standing; the button must go on doing what it says.
#[test]
fn a_question_asked_under_another_waits_for_it() {
    let mut app = asked_to_clear_all();
    let ran = Arc::new(AtomicBool::new(false));
    let marked = Arc::clone(&ran);
    app.world_mut().resource_mut::<Confirm>().ask(
        "other",
        "other",
        "other",
        move |_: &mut bevy_ecs::prelude::World| marked.store(true, Ordering::SeqCst),
    );
    settle(&mut app);
    assert!(composed_frame(&app).contains("清 除 全 部 快 取"));

    press_key(&mut app, Key::Tab);
    press_key(&mut app, Key::Enter);
    settle(&mut app);

    assert!(!holds_first(&app), "the standing question was not answered");
    assert!(
        !ran.load(Ordering::SeqCst),
        "the button ran what it did not say"
    );
}

/// On a small screen a question is wrapped to the box it gets, and read to
/// its end.
#[test]
fn a_question_is_whole_on_a_small_screen() {
    let mut app = headless_app();
    resize(&mut app, 40, 12);
    for line in ["settings-open", "tab-go 4", "feed-remove"] {
        run_command(&mut app, line);
        settle(&mut app);
    }
    settle(&mut app);

    assert!(is_asking(&app));
    let frame = composed_frame(&app);
    assert!(frame.contains("移 除 。"), "{frame}");
}

//! The row a finger reaches: its buttons, where they are drawn, what a
//! click on one does, and the keyboard row taking a click too.

use crate::common::command::CommandContext;
use crate::common::keys::{Holder, Key, bindings};

use super::{Button, TOUCH_ROWS, buttons, global_buttons, touch_row};
use crate::ui::chrome::hints::{Press, hints_for};
use crate::ui::chrome::layout::Slot;
use crate::ui::chrome::theme::Theme;
use crate::ui::test_harness::{
    column_of, headless_app, holder, placed_at, popup, read_text, run_command, settle, target_of,
    touch_on,
};
use plurimus::ratatui_core::layout::Rect;
use plurimus::testing::{character, click, composed_frame, press_key};

/// A reader holding everything a command could ask for.
const EVERYTHING: CommandContext = CommandContext::EVERYTHING;

fn reader_buttons(is_sounding: bool) -> Vec<Button> {
    buttons(
        &hints_for(Holder::Reader, false, &EVERYTHING, bindings()).0,
        is_sounding,
    )
}

fn reading_app() -> bevy_app::App {
    let mut app = headless_app();
    read_text(&mut app, &"今天天氣很好。".repeat(40));
    settle(&mut app);
    app
}

/// A hint naming two keys is two buttons, each with the way it moves; a
/// key that only moves a cursor is no button at all.
#[test]
fn a_hint_of_two_keys_is_two_buttons_and_an_arrow_is_none() {
    let shown = reader_buttons(false);
    let labels: Vec<&str> = shown.iter().map(|button| button.label.as_str()).collect();
    let label_of = |line| {
        shown
            .iter()
            .find(|button| button.press == Press::Line(line))
            .map(|button| button.label.clone())
            .unwrap_or_default()
    };

    assert!(label_of("chapter-next").ends_with(" ▶"), "{labels:?}");
    assert!(label_of("chapter-previous").starts_with("◀ "), "{labels:?}");
    assert!(
        !shown.iter().any(|button| matches!(
            button.press,
            Press::Line(line) if line.starts_with("focus-move")
        ) || matches!(button.press, Press::Key(key) if key.is_arrow())),
        "an arrow made a button: {labels:?}"
    );
}

/// Where a stride goes turns with the text, so its arrows are no buttons:
/// the two sentence steps stand in their place, next after the play button.
#[test]
fn the_arrows_under_alt_are_the_two_sentence_buttons() {
    let shown = reader_buttons(false);
    let presses: Vec<Press> = shown.iter().map(|button| button.press).collect();

    assert_eq!(
        presses[1..3],
        [
            Press::Line("sentence-next"),
            Press::Line("sentence-previous")
        ],
        "{shown:?}"
    );
    assert!(shown[1].label.ends_with(" ▶"), "{shown:?}");
    assert!(shown[2].label.starts_with("◀ "), "{shown:?}");
    assert!(
        !presses.iter().any(|press| matches!(
            press,
            Press::Line(line) if line.starts_with("focus-stride")
        )),
        "an arrow under Alt made a button: {shown:?}"
    );
}

/// The play button says what a press would do now.
#[test]
fn the_play_button_offers_to_pause_while_the_voice_reads() {
    let playing = |is_sounding| {
        reader_buttons(is_sounding)
            .into_iter()
            .find(|button| button.press == Press::Line("playback-toggle"))
            .expect("a play button")
            .label
    };

    assert!(playing(true).starts_with("⏸ "));
    assert!(playing(false).starts_with("▶ "));
}

/// Laid out for a finger, the row is three rows tall and the page gives
/// them up; laid out for the keyboard again, it is one.
#[test]
fn the_touch_row_takes_three_rows_from_the_page() {
    let mut app = reading_app();
    let page = placed_at(&app, Slot::Page).height;

    touch_on(&mut app);

    assert_eq!(placed_at(&app, Slot::Hints).height, TOUCH_ROWS);
    assert_eq!(placed_at(&app, Slot::Page).height, page - (TOUCH_ROWS - 1));
}

/// A click on a button runs what it names.
#[test]
fn a_click_on_a_button_runs_it() {
    let mut app = reading_app();
    touch_on(&mut app);
    let button = target_of(&app, "dictionary-toggle");
    assert_eq!(button.height, TOUCH_ROWS);

    click(&mut app, button.x + button.width / 2, button.y + 1);
    settle(&mut app);
    settle(&mut app);

    assert!(popup(&mut app).is_some(), "{}", composed_frame(&app));
}

/// The keys at the row's right take a click as the rest do.
#[test]
fn a_click_on_the_settings_or_the_commands_opens_them() {
    for (key, opened) in [(",", Holder::Settings), ("/", Holder::Palette)] {
        let mut app = reading_app();
        let row = placed_at(&app, Slot::Hints).y;
        let at = column_of(&app, row, key).unwrap_or_else(|| panic!("{}", composed_frame(&app)));

        click(&mut app, at, row);
        settle(&mut app);

        assert_eq!(holder(&mut app), opened, "{key}");
    }
}

/// The keyboard row takes a click too: on a key, or on the word after it.
#[test]
fn a_click_on_a_keyboard_hint_runs_it() {
    // The word is two cells on from the key, and its last cell three past
    // that, in whichever language the process is set to.
    for past_the_key in [0, 2, 5] {
        let mut app = reading_app();
        let row = placed_at(&app, Slot::Hints).y;
        let key = column_of(&app, row, "?").unwrap_or_else(|| panic!("{}", composed_frame(&app)));

        click(&mut app, key + past_the_key, row);
        settle(&mut app);

        assert_eq!(
            holder(&mut app),
            Holder::Help,
            "{past_the_key} past the key"
        );
    }
}

/// Each key of a hint naming two is a click target of its own, so `]`
/// and `[` in `]/[` run different lines.
#[test]
fn each_key_of_a_keyboard_hint_is_its_own_target() {
    let (hints, _) = hints_for(Holder::Reader, false, &EVERYTHING, bindings());
    let chapter = hints
        .iter()
        .find(|hint| hint.keys() == "]/[")
        .expect("the chapter hint");

    assert_eq!(chapter.spans, [(0, 1), (2, 3)]);
    assert_eq!(
        chapter
            .presses()
            .map(|(_, press)| press)
            .collect::<Vec<_>>(),
        [Press::Line("chapter-next"), Press::Line("chapter-previous")]
    );
}

/// A widget's own key, which has no line, is pressed as the keyboard
/// would press it: the contents' Enter goes to the chapter under its
/// cursor.
#[test]
fn a_widgets_own_key_is_pressed_as_itself() {
    let shown = buttons(
        &hints_for(Holder::Contents, false, &EVERYTHING, bindings()).0,
        false,
    );
    assert!(
        shown
            .iter()
            .any(|button| button.press == Press::Key(Key::Enter)),
        "{shown:?}"
    );
}

/// The ways in on the welcome are run by a tap on them.
#[test]
fn a_tap_on_a_way_in_runs_it() {
    let mut app = headless_app();
    settle(&mut app);
    let page = placed_at(&app, Slot::Page);
    let first_way_in = page.y + crate::ui::reading::welcome::WAYS_IN_TOP as u16;
    let x = page.x + page.width / 2;

    click(&mut app, x, first_way_in);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Choosing);
}

/// The last way in, a tap away like the others, opens the dictionaries.
#[test]
fn the_last_way_in_opens_the_dictionaries() {
    let mut app = headless_app();
    settle(&mut app);
    let page = placed_at(&app, Slot::Page);
    let last_way_in = page.y + crate::ui::reading::welcome::WAYS_IN_TOP as u16 + 5;
    let x = page.x + page.width / 2;
    let frame = composed_frame(&app);
    let row = frame.lines().nth(usize::from(last_way_in));
    assert!(row.is_some_and(|row| row.contains("z ")), "{frame}");

    click(&mut app, x, last_way_in);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Dictionaries);
}

/// Every overlay still lays out in the body a three-row bar leaves at the
/// smallest size the frame is drawn in: none reaches down over the bar.
#[test]
fn every_overlay_fits_above_the_touch_row() {
    for line in [
        "contents-toggle",
        "settings-open; tab-go 2",
        "settings-open",
        "help-open",
        "messages-open",
        "words-open",
        "settings-open; tab-go 3",
        "settings-open; tab-go 4",
        "book-open",
        "page-open",
        "paste-open",
        "sheet-open",
    ] {
        let mut app = reading_app();
        touch_on(&mut app);
        for step in line.split("; ") {
            run_command(&mut app, step);
            settle(&mut app);
        }
        settle(&mut app);

        let bar = placed_at(&app, Slot::Hints);
        let body_bottom = placed_at(&app, Slot::Frame).bottom();
        assert!(body_bottom <= bar.y, "{line}: the frame reaches the bar");
        let frame = composed_frame(&app);
        for (row, corner) in [(bar.y, '┌'), (bar.bottom() - 1, '└')] {
            let drawn = frame.lines().nth(usize::from(row)).unwrap_or_default();
            assert!(drawn.trim_start().starts_with(corner), "{line}:\n{frame}");
        }
    }
}

/// The card's buttons lead the row only while the reader holds the
/// keyboard: an overlay opened over the card has a row of its own.
#[test]
fn the_cards_buttons_are_the_readers_alone() {
    let hints = |holder| hints_for(holder, true, &EVERYTHING, bindings()).0;
    let saves = |holder| {
        super::touch_buttons(&hints(holder), holder, true, false)
            .0
            .iter()
            .any(|button| button.press == Press::Line("dictionary-next"))
    };

    assert!(saves(Holder::Reader));
    assert!(!saves(Holder::Sheet));
}

/// The play button follows the voice each time it is held and let go:
/// it offers to pause while the voice sounds, and to play while it is
/// held, however many times the space bar is pressed.
#[test]
fn the_play_button_follows_every_pause_and_resume() {
    let mut app = crate::ui::test_harness::voiced(headless_app());
    read_text(&mut app, "今天天氣很好。我們去公園。");
    touch_on(&mut app);
    let row = |app: &bevy_app::App| {
        let y = placed_at(app, Slot::Hints).y + 1;
        composed_frame(app)
            .lines()
            .nth(usize::from(y))
            .unwrap_or_default()
            .to_owned()
    };
    assert!(row(&app).contains('▶'), "{}", row(&app));

    press_key(&mut app, character(' '));
    crate::ui::test_harness::answer_speech(&mut app);
    settle(&mut app);
    assert!(row(&app).contains('⏸'), "playing: {}", row(&app));

    for _ in 0..2 {
        press_key(&mut app, character(' '));
        settle(&mut app);
        assert!(
            row(&app).contains('▶') && !row(&app).contains('⏸'),
            "held: {}",
            row(&app)
        );

        press_key(&mut app, character(' '));
        settle(&mut app);
        assert!(row(&app).contains('⏸'), "let go: {}", row(&app));
    }
}

/// For a finger the row ends on the settings, the commands and the help at
/// its far right, in that order, and a tap on one runs it.
#[test]
fn the_touch_row_ends_on_the_buttons_every_view_reaches() {
    let mut app = reading_app();
    touch_on(&mut app);
    let row = placed_at(&app, Slot::Hints).y + 1;
    let at = |app: &bevy_app::App, word| {
        column_of(app, row, word).unwrap_or_else(|| panic!("{word}: {}", composed_frame(app)))
    };

    let (settings, commands, help) = (at(&app, "設"), at(&app, "指"), at(&app, "說"));
    assert!(
        settings < commands && commands < help,
        "{}",
        composed_frame(&app)
    );
    let width = placed_at(&app, Slot::Hints).width;
    assert_eq!(help + 6, width, "{}", composed_frame(&app));

    click(&mut app, settings, row);
    settle(&mut app);
    assert_eq!(holder(&mut app), Holder::Settings);
}

/// On a narrow row the settings' button, then the commands', give way to
/// the first of the view in hand.
#[test]
fn a_narrow_touch_row_keeps_a_button_of_the_view() {
    let globals = global_buttons(&hints_for(Holder::Reader, false, &EVERYTHING, bindings()).1);
    let width = |buttons: &[Button]| buttons.iter().map(super::width_of).sum::<u16>();
    let first = reader_buttons(false).swap_remove(0);
    let all = width(std::slice::from_ref(&first)) + super::GLOBALS_GAP + width(&globals);
    let presses = |cols| {
        let area = Rect::new(0, 0, cols, TOUCH_ROWS);
        let theme = Theme::default();
        let (_, targets) = touch_row(reader_buttons(false), None, globals.clone(), area, &theme);
        targets
            .into_iter()
            .map(|(_, press)| press)
            .collect::<Vec<_>>()
    };
    let [settings, commands, help] = [0, 1, 2].map(|at| globals[at].press);

    assert_eq!(presses(all), [first.press, settings, commands, help]);
    assert_eq!(presses(all - 1), [first.press, commands, help]);
    let without_settings = all - width(&globals[..1]);
    assert_eq!(presses(without_settings - 1), [first.press, help]);
}

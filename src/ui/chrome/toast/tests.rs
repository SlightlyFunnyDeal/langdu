//! What the reader is told, and how plurimus's toasts show it.

use bevy_input::keyboard::Key;
use plurimus::widgets::{ToastKind, ToastTheme};

use super::{Kind, MOST_TOASTS, Toasts};
use crate::client::settings::{Setting, ThemeName};
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::overlay::Backdrop;
use crate::ui::chrome::theme::Palette;
use crate::ui::chrome::theme::Theme;
use crate::ui::settings::Preferences;
use crate::ui::test_harness::{
    click_at, focused, headless_app, is_open, read_text, run_command, said, settle,
};
use plurimus::testing::{character, composed_buffer, composed_frame, press_key};

/// A stack rather than one slot: a second message must not take the
/// first's place before it has been read.
#[test]
fn the_newest_stands_above_what_came_before_it() {
    let mut toasts = Toasts::default();
    toasts.say("其一");
    toasts.say("其二");

    let standing: Vec<&str> = toasts.standing().collect();
    assert_eq!(standing, ["其二", "其一"]);
}

/// A warning is what a reader is likeliest to need twice, so it
/// outstands the news said beside it.
#[test]
fn a_warning_stands_longer_than_news() {
    assert!(Kind::Warning.window() > Kind::Info.window());

    let mut toasts = Toasts::default();
    toasts.say("其一");
    toasts.warn("其二");
    let kinds: Vec<Kind> = toasts.journal().iter().map(|said| said.kind).collect();
    assert_eq!(kinds, [Kind::Info, Kind::Warning]);
}

#[test]
fn only_so_many_stand_at_once() {
    let mut toasts = Toasts::default();
    for at in 0..8 {
        toasts.say(format!("第{at}"));
    }

    assert_eq!(toasts.standing().count(), MOST_TOASTS);
    assert_eq!(toasts.latest(), Some("第7"));
}

/// What was refused is a warning, which stands the longer while.
#[test]
fn a_refusal_is_said_as_a_warning() {
    let mut app = headless_app();

    run_command(&mut app, "page-go 1");

    let journal = app.world().resource::<Toasts>().journal();
    assert_eq!(journal.last().map(|said| said.kind), Some(Kind::Warning));
}

/// Nothing is asked of a reader with no text, so a command that needs
/// one refuses rather than working on an empty page.
#[test]
fn a_command_needing_a_text_is_refused_before_there_is_one() {
    let mut app = headless_app();

    run_command(&mut app, "page-go 1");

    assert_eq!(said(&app), Some("尚無文字"));
}

/// The window closes on its own clock, so the screen has to hear about
/// it without a key being pressed.
#[test]
fn a_lapsed_toast_leaves_the_screen() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    run_command(&mut app, "page-go 尾");
    settle(&mut app);
    assert!(composed_frame(&app).contains("不 是 頁 碼"));

    app.world_mut().resource_mut::<Toasts>().pretend_lapsed();
    settle(&mut app);

    let frame = composed_frame(&app);
    assert!(!frame.contains("不 是 頁 碼"), "{frame}");
}

/// Where `said` is drawn: its row, and the column it starts at.
fn drawn_at(frame: &str, said: &str) -> Option<(usize, usize)> {
    frame.lines().enumerate().find_map(|(row, line)| {
        let at = line.find(said)?;
        Some((row, line[..at].chars().count()))
    })
}

/// An app that has been told `said`, one message after another.
fn told(said: &[&str]) -> bevy_app::App {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    for one in said {
        app.world_mut().resource_mut::<Toasts>().say(*one);
        settle(&mut app);
    }
    // The countdown is laid out from the toast's place in the frame before.
    settle(&mut app);
    settle(&mut app);
    app
}

/// The stack hangs from the top right of the body, under the frame's
/// head, the newest on top.
#[test]
fn toasts_hang_at_the_top_right_newest_on_top() {
    let app = told(&["first", "second"]);
    let frame = composed_frame(&app);

    let first = drawn_at(&frame, "first").expect("the first is drawn");
    let second = drawn_at(&frame, "second").expect("the second is drawn");
    assert!(
        second.0 < first.0,
        "the newest is under the oldest: {frame}"
    );
    assert!(second.0 <= 3, "it hangs below the top: {frame}");
    let width = frame.lines().next().map_or(0, |line| line.chars().count());
    assert!(first.1 > width / 2, "it hangs at the left: {frame}");
}

/// Only so many are drawn, the oldest going first.
#[test]
fn only_so_many_are_drawn() {
    let said: Vec<String> = (0..=MOST_TOASTS).map(|at| format!("news{at}")).collect();
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let app = told(&said);
    let frame = composed_frame(&app);

    assert!(!frame.contains("news0"), "the oldest stayed: {frame}");
    assert!(frame.contains(&format!("news{MOST_TOASTS}")), "{frame}");
}

/// A click ends a toast, and its message no longer stands; Escape, which
/// closes what the reader opened, leaves it.
#[test]
fn a_click_ends_a_toast_and_escape_does_not() {
    let mut app = told(&["clicked"]);
    press_key(&mut app, Key::Escape);
    settle(&mut app);
    let frame = composed_frame(&app);
    let (row, col) = drawn_at(&frame, "clicked").expect("Escape ended it");

    let at = |n: usize| u16::try_from(n).expect("on the screen");
    click_at(&mut app, at(col), at(row));
    settle(&mut app);

    assert!(!composed_frame(&app).contains("clicked"));
    assert_eq!(app.world().resource::<Toasts>().latest(), None);
}

/// The toasts are drawn in the theme: on its paper, a warning in a border
/// of its warning colour, and a new theme reaches them.
#[test]
fn toasts_are_drawn_in_the_theme() {
    let mut app = told(&[]);
    let paper = |app: &bevy_app::App, kind| {
        let looks = app.world().resource::<ToastTheme>();
        (looks.look(kind).background, looks.look(kind).border)
    };
    let rgb = |color| match color {
        plurimus::ratatui_core::style::Color::Rgb(red, green, blue) => {
            bevy_color::Color::srgb_u8(red, green, blue)
        }
        other => panic!("{other:?} is not RGB"),
    };

    for name in [ThemeName::Light, ThemeName::Dark] {
        let mut preferences = app.world_mut().resource_mut::<Preferences>();
        preferences.change(&Setting::Theme(name)).expect("kept");
        settle(&mut app);
        let palette = Palette::named(name, None);
        let ground = palette.ground.expect("a ground");
        let warning = palette.warning.fg.expect("a warning colour");
        assert_eq!(paper(&app, ToastKind::INFO).0, rgb(ground.bg), "{name:?}");
        assert_eq!(paper(&app, ToastKind::WARNING).1, rgb(warning), "{name:?}");
    }
}

/// A toast whose time runs out leaves the screen, and what stands with it.
#[test]
fn a_toast_whose_time_runs_out_stands_no_longer() {
    let mut app = told(&[]);
    let told = (app.world_mut().resource_mut::<Toasts>())
        .say_for("brief", std::time::Duration::from_millis(1));
    settle(&mut app);
    std::thread::sleep(std::time::Duration::from_millis(20));
    settle(&mut app);
    settle(&mut app);

    assert!(!app.world().resource::<Toasts>().is_standing(told));
    assert!(!composed_frame(&app).contains("brief"));
}

/// A timed toast shows its time left along its foot, in the ink rather than
/// the border's colour, so that it can be seen.
#[test]
fn a_toast_shows_its_time_left_along_its_foot() {
    let app = told(&["counting"]);
    let frame = composed_frame(&app);
    assert!(
        inked_foot(&app, "counting") > 0,
        "no time left is drawn along the foot: {frame}"
    );
}

/// How many cells of the foot under `said` are drawn in the ink, which is
/// the time it has left.
fn inked_foot(app: &bevy_app::App, said: &str) -> usize {
    let (row, _) = drawn_at(&composed_frame(app), said).expect("drawn");
    let ink = app.world().resource::<Theme>().ground.expect("a ground").fg;
    let buffer = composed_buffer(app);
    let foot = u16::try_from(row + 1).expect("on the screen");
    (0..buffer.area.width)
        .filter(|&x| buffer[(x, foot)].fg == ink && buffer[(x, foot)].symbol() != " ")
        .count()
}

/// A toast over an open overlay still ends at a click, and the overlay
/// stays: what stands over the overlay takes the pointer before it does.
#[test]
fn a_toast_over_an_overlay_ends_at_a_click() {
    let mut app = told(&[]);
    press_key(&mut app, character(','));
    settle(&mut app);
    app.world_mut().resource_mut::<Toasts>().say("over");
    settle(&mut app);
    settle(&mut app);
    let frame = composed_frame(&app);
    let (row, col) = drawn_at(&frame, "over").expect("drawn over the overlay");

    let at = |n: usize| u16::try_from(n).expect("on the screen");
    click_at(&mut app, at(col), at(row));
    settle(&mut app);

    assert!(!composed_frame(&app).contains("over"), "the toast stayed");
    assert!(is_open::<Backdrop>(&mut app), "the overlay closed");
}

/// A message that stays outlives every kind's time, has its words changed
/// where it stands, and goes when it is ended.
#[test]
fn a_toast_that_stays_changes_and_ends() {
    let mut app = told(&[]);
    let told = app
        .world_mut()
        .resource_mut::<Toasts>()
        .stay(Kind::Info, "working");
    settle(&mut app);
    settle(&mut app);
    assert!(composed_frame(&app).contains("working"));

    (app.world_mut().resource_mut::<Toasts>()).update(told, "halfway");
    settle(&mut app);
    settle(&mut app);
    let frame = composed_frame(&app);
    assert!(
        frame.contains("halfway") && !frame.contains("working"),
        "{frame}"
    );
    let journal = app.world().resource::<Toasts>().journal();
    assert_eq!(
        journal.last().map(|said| said.text.as_str()),
        Some("working"),
        "a change is not journalled"
    );

    app.world_mut().resource_mut::<Toasts>().end(told);
    settle(&mut app);
    assert!(!composed_frame(&app).contains("halfway"));
}

/// A message that stays, and an error, are sticky: they have no time to run
/// out, and draw no countdown.
#[test]
fn what_stays_has_no_time_to_run_out() {
    let mut app = told(&[]);
    app.world_mut()
        .resource_mut::<Toasts>()
        .stay(Kind::Info, "staying");
    app.world_mut()
        .resource_mut::<Toasts>()
        .tell(Kind::Error, "broken");
    // As long as a timed toast takes to draw its countdown.
    for _ in 0..3 {
        settle(&mut app);
    }

    let looks = app.world().resource::<ToastTheme>();
    assert_eq!(looks.look(ToastKind::ERROR).life, None);
    assert_eq!(inked_foot(&app, "staying"), 0, "{}", composed_frame(&app));
    assert_eq!(inked_foot(&app, "broken"), 0, "{}", composed_frame(&app));
}

/// What was ended, clicked away or pushed past the cap is left alone by a
/// later change or end: its `Told` names nothing standing.
#[test]
fn a_change_to_what_no_longer_stands_does_nothing() {
    let mut toasts = Toasts::default();
    let gone = toasts.stay(Kind::Info, "gone");
    toasts.end(gone);
    toasts.say("standing");
    let journalled = toasts.journal().len();

    toasts.update(gone, "back");
    toasts.end(gone);

    assert_eq!(toasts.latest(), Some("standing"));
    assert_eq!(toasts.journal().len(), journalled);
}

/// Past four timed messages the oldest timed one goes; an error and a
/// message that stays are never pushed out.
#[test]
fn what_stays_is_not_pushed_out() {
    let mut app = told(&[]);
    let mut toasts = app.world_mut().resource_mut::<Toasts>();
    let staying = toasts.stay(Kind::Info, "staying");
    toasts.tell(Kind::Error, "broken");
    settle(&mut app);
    for at in 0..=MOST_TOASTS {
        app.world_mut()
            .resource_mut::<Toasts>()
            .say(format!("news{at}"));
        settle(&mut app);
    }
    settle(&mut app);

    assert!(composed_frame(&app).contains("staying"));
    let toasts = app.world().resource::<Toasts>();
    assert!(toasts.is_standing(staying));
    let standing: Vec<&str> = toasts.standing().collect();
    assert!(standing.contains(&"broken"), "{standing:?}");
    assert!(!standing.contains(&"news0"), "{standing:?}");
    assert_eq!(standing.len(), MOST_TOASTS + 2, "{standing:?}");
}

/// A key a toast offers is run once when pressed, not once by the reader's
/// keys and again by the toast's.
#[test]
fn a_key_a_toast_offers_runs_once() {
    let mut alone = told(&[]);
    press_key(&mut alone, Key::ArrowRight);
    let once = focused(&alone).map(str::to_owned);

    let mut offered = told(&[]);
    let keys = offered.world().resource::<Keys>();
    let right = *(keys.0.bindings().iter())
        .find(|binding| binding.line == "focus-move right")
        .expect("→ is bound");
    let mut toasts = offered.world_mut().resource_mut::<Toasts>();
    let told = toasts.stay(Kind::Info, "offering");
    toasts.offer(told, right, "next");
    settle(&mut offered);
    settle(&mut offered);
    assert!(composed_frame(&offered).contains("→ next"));
    press_key(&mut offered, Key::ArrowRight);

    assert_eq!(focused(&offered).map(str::to_owned), once);
}

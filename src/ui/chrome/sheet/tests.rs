//! The sheet of every command: what it lists, what a tap on a button
//! does, and the faces that ask for a page or a scope.

use crate::common::command::CommandContext;
use crate::common::command::other::SHEET_OPEN;
use bevy_app::App;
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::Style;

use super::{Drawn, Pick, Sheet, View, every_command};
use crate::ui::chrome::keys::Holder;
use crate::ui::test_harness::{
    click_at, headless_app, holder, page_index, read_text, run_command, settle, target_of, touch_on,
};
use plurimus::testing::press_key;

fn reading_app() -> App {
    let mut app = headless_app();
    read_text(&mut app, &"今天天氣很好。".repeat(400));
    settle(&mut app);
    touch_on(&mut app);
    app
}

fn open_sheet(app: &mut App) {
    run_command(app, SHEET_OPEN.name);
    settle(app);
    settle(app);
}

/// The open sheet's face and its buttons, if it is open.
fn sheet(app: &mut App) -> Option<(View, Vec<(Rect, Pick)>)> {
    let world = app.world_mut();
    let mut sheets = world.query::<&Sheet>();
    sheets
        .single(world)
        .ok()
        .map(|sheet| (sheet.view, sheet.targets.clone()))
}

/// What the open sheet's buttons do, in the order they are drawn.
fn picks(app: &mut App) -> Vec<Pick> {
    sheet(app).map_or_else(Vec::new, |(_, targets)| {
        targets.iter().map(|(_, pick)| *pick).collect()
    })
}

fn view(app: &mut App) -> Option<View> {
    sheet(app).map(|(view, _)| view)
}

/// Taps the sheet's button that does `pick`.
fn tap(app: &mut App, pick: Pick) {
    let at = sheet(app)
        .and_then(|(_, targets)| targets.into_iter().find(|(_, drawn)| *drawn == pick))
        .map_or_else(|| panic!("no button does {pick:?}"), |(rect, _)| rect);
    click_at(app, at.x + 1, at.y);
    settle(app);
    settle(app);
}

/// The row along the bottom ends on the button to every command, and a
/// tap on it opens the sheet.
#[test]
fn the_more_button_opens_the_sheet() {
    let mut app = reading_app();
    let more = target_of(&app, SHEET_OPEN.name);

    click_at(&mut app, more.x + 1, more.y + 1);
    settle(&mut app);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Sheet);
}

/// It lists what this reader can run now: with no text read in, nothing
/// that works on a text.
#[test]
fn it_lists_only_what_can_run() {
    let mut empty = headless_app();
    touch_on(&mut empty);
    open_sheet(&mut empty);
    let unread = picks(&mut empty);
    assert!(
        !unread.contains(&Pick::Run("contents-toggle")),
        "{unread:?}"
    );
    assert!(unread.contains(&Pick::Run("settings-open")), "{unread:?}");
}

/// What the sheet lists with everything a command could need.
const EVERY_BUTTON: &[&str] = &[
    "page-next",
    "page-previous",
    "translation-toggle",
    "contents-toggle",
    "chapter-next",
    "chapter-previous",
    "page-go",
    "sentence-next",
    "sentence-previous",
    "line-start",
    "line-end",
    "orientation-toggle",
    "tones-toggle",
    "pinyin-toggle",
    "card-reading-next",
    "playback-toggle",
    "sentence-replay",
    "sentence-loop",
    "sentence-shadow",
    "respeak",
    "queue-chapter",
    "queue-book",
    "speed-slower",
    "speed-faster",
    "auto-queue",
    "auto-translate",
    "dictionary-toggle",
    "dictionary-next",
    "dictionary-previous",
    "retranslate",
    "translate-chapter",
    "translate-book",
    "word-save",
    "word-speak",
    "words-open",
    "words-export",
    "dictionary-import",
    "find-open",
    "jump-back",
    "page-open",
    "paste-open",
    "recent-open",
    "book-open",
    "clipboard-open",
    "article-refresh",
    "import-load",
    "export",
    "news-open",
    "links-open",
    "later-add",
    "help-open",
    "cache-clear",
    "settings-open",
    "dictionaries-open",
    "messages-open",
    "quit",
];

/// What it lists with nothing read in.
const WITH_NOTHING_READ: &[&str] = &[
    "orientation-toggle",
    "tones-toggle",
    "pinyin-toggle",
    "card-reading-next",
    "speed-slower",
    "speed-faster",
    "auto-queue",
    "auto-translate",
    "words-open",
    "words-export",
    "dictionary-import",
    "page-open",
    "paste-open",
    "recent-open",
    "book-open",
    "clipboard-open",
    "news-open",
    "later-add",
    "help-open",
    "cache-clear",
    "settings-open",
    "dictionaries-open",
    "messages-open",
    "quit",
];

/// The commands the sheet lists for `available`, in the order drawn.
fn listed(available: &CommandContext) -> Vec<&'static str> {
    let mut drawn = Drawn::new(Rect::new(0, 0, 76, 19));
    every_command(&mut drawn, available, Style::new());
    drawn
        .targets
        .iter()
        .map(|(_, pick)| match *pick {
            Pick::Run(name) | Pick::AskPage(name) | Pick::AskScope(name) => name,
            other => panic!("{other:?} is on the list of commands"),
        })
        .collect()
}

/// Every button there is, with everything a command could need, and the
/// ones left with nothing read in.
#[test]
fn it_lists_these_commands_and_no_others() {
    assert_eq!(listed(&CommandContext::EVERYTHING), EVERY_BUTTON);
    assert_eq!(listed(&CommandContext::default()), WITH_NOTHING_READ);
}

/// A command's button runs it and puts the sheet away first, so what it
/// opens is not under the sheet.
#[test]
fn a_command_runs_and_the_sheet_closes() {
    let mut app = reading_app();
    open_sheet(&mut app);

    tap(&mut app, Pick::Run("contents-toggle"));

    assert_eq!(view(&mut app), None, "the sheet stayed open");
    assert_eq!(holder(&mut app), Holder::Contents);
}

/// The page is asked for by stepping, not typing, and gone to on a tap.
#[test]
fn a_page_is_stepped_to_and_gone_to() {
    let mut app = reading_app();
    open_sheet(&mut app);

    tap(&mut app, Pick::AskPage("page-go"));
    assert_eq!(view(&mut app), Some(View::Page("page-go", 0)));
    tap(&mut app, Pick::Step("page-go", 0));
    assert_eq!(
        view(&mut app),
        Some(View::Page("page-go", 0)),
        "it stepped before the first"
    );
    tap(&mut app, Pick::Step("page-go", 1));
    tap(&mut app, Pick::Step("page-go", 2));
    assert_eq!(view(&mut app), Some(View::Page("page-go", 2)));

    tap(&mut app, Pick::Go("page-go", 2));

    assert_eq!(page_index(&app), 2);
    assert_eq!(view(&mut app), None);
}

/// The cache's scope is picked from two buttons, and clearing all of it
/// still asks first.
#[test]
fn clearing_everything_is_picked_and_still_asked() {
    let mut app = reading_app();
    open_sheet(&mut app);

    tap(&mut app, Pick::AskScope("cache-clear"));
    assert_eq!(view(&mut app), Some(View::Scope("cache-clear")));
    tap(&mut app, Pick::Clear("cache-clear", "all"));

    assert_eq!(holder(&mut app), Holder::Confirm);
}

/// Esc puts it away, as every overlay goes.
#[test]
fn escape_closes_the_sheet() {
    let mut app = reading_app();
    open_sheet(&mut app);
    assert_eq!(holder(&mut app), Holder::Sheet);

    press_key(&mut app, Key::Escape);
    settle(&mut app);

    assert_eq!(view(&mut app), None);
    assert_eq!(holder(&mut app), Holder::Reader);
}

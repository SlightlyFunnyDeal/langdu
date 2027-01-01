//! The row along the bottom: which keys it names, in what order they give
//! way, and the keys at its right.

use std::collections::HashMap;

use crate::common::command::{CommandContext, find};
use crate::common::keymap::Keymap;
use crate::common::keys::{Holder, bindings, spelled, spelled_bare};
use bevy_input::keyboard::Key;

use plurimus::terminal::TerminalSize;

use super::fit::{Fitted, fitted};
use super::{Hint, hints_for};
use crate::ui::chrome::layout::Slot;
use crate::ui::settings::Screen;
use crate::ui::test_harness::{
    column_of, fixture_session, focused, headless_app, headless_parts_app, headless_session_app,
    jobs_screen, last_row, open_paste, placed_at, read_text, settle,
};
use plurimus::testing::{character, click, press_key};

/// A reader holding everything a command could ask for.
const EVERYTHING: CommandContext = CommandContext::EVERYTHING;

/// Room enough for every hint there is.
const WIDE: u16 = 400;

/// Every key the table ranks for `holder` is named, by its own spelling,
/// once the row has room for them all.
#[test]
fn every_ranked_key_of_every_holder_is_hinted() {
    for holder in Holder::ALL {
        let row = hints_for(holder, false, &EVERYTHING, bindings());
        let Fitted { hints, .. } = fitted(row, WIDE);
        let named: Vec<&str> = hints.iter().map(Hint::keys).collect();
        for binding in bindings() {
            if binding.hint.is_none() || !binding.when.allows(holder) {
                continue;
            }
            let key = spelled(&binding.key, binding.held);
            let bare = spelled_bare(&binding.key, binding.held);
            assert!(
                named.iter().any(|keys| keys.contains(&bare)),
                "{holder:?} does not hint {key} for {}: {named:?}",
                binding.line
            );
        }
    }
}

/// The keys to the settings, the commands and the help end the row, each
/// where a key reaches it, and are never ranked among the rest: a box
/// that would type `,`, `/` or `?` names only what no letter reaches.
#[test]
fn the_row_ends_on_the_keys_every_view_reaches() {
    let globals = |holder| {
        let (hints, globals) = hints_for(holder, false, &EVERYTHING, bindings());
        for global in &globals {
            let ranked = hints.iter().any(|hint| hint.keys() == global.keys());
            assert!(!ranked, "{holder:?} ranked {global:?}");
        }
        globals
            .iter()
            .map(|hint| hint.keys().to_owned())
            .collect::<Vec<_>>()
    };

    assert_eq!(globals(Holder::Reader), [",", "/", "?"]);
    assert_eq!(globals(Holder::Contents), ["F1", "?"]);
    assert_eq!(globals(Holder::Import), ["Esc", "F1"]);
    assert_eq!(globals(Holder::Palette), ["Esc"]);
}

/// Where Esc closes the overlay in front, the row's right names it and no
/// hint at the left does, alone or run together with another key.
#[test]
fn the_close_is_named_at_the_right_and_nowhere_else() {
    let mut overlays = 0;
    for holder in Holder::ALL {
        let is_closed = bindings()
            .iter()
            .any(|binding| binding.line == "overlay-close" && binding.when.allows(holder));
        if !is_closed {
            continue;
        }
        overlays += 1;
        let (hints, globals) = hints_for(holder, false, &EVERYTHING, bindings());
        assert_eq!(globals[0].keys(), "Esc", "{holder:?}: {globals:?}");
        assert!(
            hints.iter().all(|hint| !hint.keys().contains("Esc")),
            "{holder:?}: {hints:?}"
        );
    }
    assert!(overlays > 0);
}

/// What gives way first is the least useful: one cell short of the whole
/// row drops the last hint and nothing else.
#[test]
fn the_least_useful_hint_gives_way_first() {
    let row = hints_for(Holder::Reader, false, &EVERYTHING, bindings());
    let all = fitted(row.clone(), WIDE).hints;
    let count = |hints: &[Hint]| u16::try_from(hints.len()).expect("a few hints");
    // Every hint and every key at the right, a gap between each, and an
    // edge either end.
    let needed: u16 = (all.iter().chain(&row.1).map(Hint::width).sum::<u16>())
        + (count(&all) + count(&row.1) - 1) * 2
        + 2;

    let tight = fitted(row.clone(), needed - 1);

    assert_eq!(
        tight.hints,
        all[..all.len() - 1],
        "it dropped the wrong one"
    );
    assert_eq!(tight.globals, row.1, "a key at the right gave way");
    assert_eq!(fitted(row, needed).hints, all);
}

/// Where the first hint does not fit beside the keys at the right, the
/// settings' goes, then the commands'; the help stays, and goes only where
/// it does not fit alone.
#[test]
fn the_settings_and_the_commands_give_way_to_the_first_hint() {
    let (hints, globals) = hints_for(Holder::Reader, false, &EVERYTHING, bindings());
    let first = hints[0].width();
    let help = globals.last().expect("the help").clone();
    let lines = |width| {
        let fitted = fitted((hints.clone(), globals.clone()), width);
        (fitted.hints.len(), fitted.globals)
    };
    // The hints named, the gap after each and the edge either end.
    let taking = |kept: &[Hint]| first + kept.iter().map(|hint| hint.width() + 2).sum::<u16>() + 2;

    assert_eq!(lines(taking(&globals)), (1, globals.clone()));
    assert_eq!(lines(taking(&globals) - 1), (1, globals[1..].to_vec()));
    assert_eq!(lines(taking(&globals[1..]) - 1), (1, vec![help.clone()]));
    assert_eq!(lines(help.width() + 2), (0, vec![help.clone()]));
    assert_eq!(lines(help.width() + 1), (0, Vec::new()));
}

/// An overlay's way out is never what gives way.
#[test]
fn closing_the_overlay_stays_on_a_narrow_row() {
    let row = hints_for(Holder::Jobs, false, &EVERYTHING, bindings());

    let narrow = fitted(row, 38);

    let keys: Vec<&str> = narrow.globals.iter().map(Hint::keys).collect();
    assert_eq!(keys.first(), Some(&"Esc"), "{keys:?}");
    assert!(!narrow.hints.is_empty(), "{keys:?}");
}

/// A key that would only be refused is not worth the room: with nothing
/// read in, the keys that work on a text are not named.
#[test]
fn a_key_the_reader_cannot_use_is_not_hinted() {
    let (hints, _) = hints_for(
        Holder::Reader,
        false,
        &CommandContext::default(),
        bindings(),
    );
    let words: Vec<&str> = hints.iter().map(|hint| hint.word.as_str()).collect();

    let playback = find("playback-toggle").expect("a command").hint();
    assert!(!words.contains(&playback.as_ref()), "{words:?}");
    assert!(words.contains(&find("quit").expect("a command").hint().as_ref()));
}

/// Bindings of one rank are one hint under the first one's word, so any two
/// that reach the same holder have to share theirs.
#[test]
fn bindings_of_one_rank_say_one_word() {
    for holder in Holder::ALL {
        let mut words = HashMap::new();
        let reaching = bindings().iter().filter(|it| it.when.allows(holder));
        for binding in reaching {
            let Some(rank) = binding.hint else { continue };
            let word = binding.command().expect("a command").0.hint();
            let said = words.entry(rank).or_insert_with(|| word.clone());
            assert_eq!(*said, word, "{holder:?}, rank {rank}, {}", binding.line);
        }
    }
}

/// Every list names the keys its pick moves on as they are bound, so a
/// reader's own are named in place of the arrows.
#[test]
fn a_list_names_the_keys_a_reader_gave_it() {
    let entries = [("list-previous", "ctrl-p"), ("list-next", "ctrl-n")]
        .map(|(line, key)| (line.to_owned(), vec![key.to_owned()]));
    let (keymap, _) = Keymap::with_overrides(&entries);

    for holder in [Holder::Palette, Holder::Words, Holder::Dictionaries] {
        let (hints, _) = hints_for(holder, false, &EVERYTHING, keymap.bindings());
        let named: Vec<&str> = hints.iter().map(Hint::keys).collect();
        assert!(named.contains(&"Ctrl+P/N"), "{holder:?}: {named:?}");
        assert!(!named.contains(&"↑↓"), "{holder:?}: {named:?}");
    }
}

/// While the popup is open its keys are what the paging keys and Enter
/// mean, so they are hinted in place of the page's.
#[test]
fn the_popup_names_its_own_keys_in_place_of_the_page() {
    let (hints, _) = hints_for(Holder::Reader, true, &EVERYTHING, bindings());
    let page = find("page-next").expect("a command").hint();

    assert_eq!(hints[0].keys(), "PgDn/PgUp");
    assert!(hints.iter().all(|hint| hint.word != page), "{hints:?}");
}

/// Two bindings of one rank are one hint, their keys run together.
#[test]
fn paired_keys_are_one_hint() {
    let (hints, _) = hints_for(Holder::Reader, false, &EVERYTHING, bindings());
    let keys: Vec<&str> = hints.iter().map(Hint::keys).collect();

    assert!(keys.contains(&"]/["), "{keys:?}");
    assert!(keys.contains(&"Alt+↑↓←→"), "{keys:?}");
    assert!(keys.contains(&"↑↓←→"), "{keys:?}");
    let (jobs, _) = hints_for(Holder::Jobs, false, &EVERYTHING, bindings());
    assert!(jobs.iter().any(|hint| hint.keys() == "Alt+↑↓"), "{jobs:?}");
}

/// Drawn, the row fits the terminal, leads with the most useful key, and
/// ends on the settings, the commands and the help at the right edge;
/// nothing of the place, the word or the voice is in it.
#[test]
fn the_drawn_row_ends_on_the_keys_every_view_reaches() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");
    settle(&mut app);
    let row = last_row(&app);

    assert!(row.starts_with(" 空 白  朗 讀"), "{row}");
    assert!(row.contains("Alt+↑↓←→ 句"), "{row}");
    assert!(
        row.trim_end().ends_with(", 設 定   / 指 令   ? 說 明"),
        "{row}"
    );
    for gone in ["頁", "今 天", "jīn", "語 音"] {
        assert!(!row.contains(gone), "{gone}: {row}");
    }
}

/// A box that would type a letter names only what no letter reaches.
#[test]
fn a_box_holding_the_keyboard_names_only_the_commands_at_the_right() {
    let mut app = headless_app();
    open_paste(&mut app);
    settle(&mut app);
    let row = last_row(&app);

    assert!(row.trim_end().ends_with("F1 指 令"), "{row}");
    assert!(!row.contains("設 定") && !row.contains("說 明"), "{row}");
}

/// Each holder's own keys are what the row names once it holds the
/// keyboard, the widget's own among them.
#[test]
fn the_row_follows_what_holds_the_keyboard() {
    let mut app = headless_app();
    read_text(&mut app, "今天天氣很好。");

    press_key(&mut app, character('t'));
    settle(&mut app);
    let listing = last_row(&app);
    assert!(listing.contains("↑↓ 移 動"), "{listing}");
    assert!(listing.contains("Enter 前 往"), "{listing}");
    assert!(listing.contains("? 說 明"), "{listing}");

    press_key(&mut app, Key::Escape);
    jobs_screen(&mut app);
    let queueing = last_row(&app);
    assert!(queueing.contains("s 開 始"), "{queueing}");
    assert!(queueing.contains("↑↓ 選 擇"), "{queueing}");
    assert!(queueing.contains("[/] 分 頁"), "{queueing}");

    press_key(&mut app, Key::F1);
    settle(&mut app);
    let prompting = last_row(&app);
    assert!(prompting.contains("Enter 執 行"), "{prompting}");
    assert!(!prompting.contains("說 明"), "{prompting}");
    assert!(!prompting.contains("指 令"), "{prompting}");
}

/// Of the arrows under Shift only the two along the line step through a
/// word's parts, so only those are named, and the hint's word runs one.
#[test]
fn the_part_hint_names_the_arrows_along_the_line() {
    let mut app = headless_parts_app();
    app.insert_resource(TerminalSize::new(240, 24));
    settle(&mut app);
    read_text(&mut app, "天氣很好。");
    settle(&mut app);
    let row = last_row(&app);
    assert!(row.contains("Shift+←→ 詞 內"), "{row}");

    let y = placed_at(&app, Slot::Hints).y;
    let word = column_of(&app, y, "詞內").expect("the hint's word");
    click(&mut app, word, y);
    settle(&mut app);
    assert_eq!(focused(&app), Some("天"), "a click on it did nothing");

    press_key(&mut app, character('v'));
    settle(&mut app);
    let row = last_row(&app);
    assert!(row.contains("Shift+↑↓ 詞 內"), "{row}");
}

/// A page of a browser translates nothing, so its row leaves the English out,
/// where the installed reader's has it.
#[test]
fn a_page_does_not_hint_the_english() {
    let named_on = |screen| {
        let mut session = fixture_session(None);
        session.preferences.draw_on(screen);
        let mut app = headless_session_app(None, session);
        read_text(&mut app, "你好世界。");
        settle(&mut app);
        last_row(&app).contains("翻 譯")
    };

    assert!(named_on(Screen::Terminal));
    assert!(!named_on(Screen::Page));
}

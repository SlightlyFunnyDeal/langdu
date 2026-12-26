use super::{Keymap, Remark, bound, key_named};
use crate::common::keys::{Held, Holder, Key, bindings};

fn entry(line: &str, keys: &[&str]) -> (String, Vec<String>) {
    (
        line.to_owned(),
        keys.iter().map(|key| (*key).to_owned()).collect(),
    )
}

/// The line the first key reaching `holder` runs.
fn runs(keymap: &Keymap, key: Key, held: Held, holder: Holder) -> Option<&'static str> {
    keymap
        .bindings()
        .iter()
        .find(|binding| binding.key == key && binding.held == held && binding.when.allows(holder))
        .map(|binding| binding.line)
}

#[test]
fn the_table_alone_is_the_keymap_and_has_no_conflict() {
    let (keymap, remarks) = Keymap::with_overrides(&[]);
    assert_eq!(remarks, []);
    assert_eq!(keymap.bindings().len(), bindings().len());
}

/// The help, the hints and a press all read the keymap, so a command a page
/// cannot do has no key there, and the rest keep theirs.
#[test]
fn a_page_binds_no_key_to_what_it_cannot_do() {
    let lines: Vec<&str> = bound(true).map(|binding| binding.line).collect();

    for gone in ["quit", "news-open", "word-speak", "dictionary-move up"] {
        assert!(
            bindings().iter().any(|binding| binding.line == gone),
            "{gone}"
        );
        assert!(!lines.contains(&gone), "{gone} has a key in a page");
    }
    for kept in ["playback-toggle", "book-open", "focus-move up"] {
        assert!(lines.contains(&kept), "{kept} has no key in a page");
    }
    assert_eq!(bound(false).count(), bindings().len());
}

#[test]
fn a_key_is_read_as_a_reader_writes_it() {
    assert_eq!(key_named("space"), Some((Key::Character(" "), Held::Bare)));
    assert_eq!(key_named("ctrl-x"), Some((Key::Character("x"), Held::Ctrl)));
    assert_eq!(key_named("Ctrl+Up"), Some((Key::ArrowUp, Held::Ctrl)));
    assert_eq!(key_named("alt-left"), Some((Key::ArrowLeft, Held::Alt)));
    assert_eq!(key_named("Alt+X"), Some((Key::Character("x"), Held::Alt)));
    assert_eq!(key_named("F1"), Some((Key::F1, Held::Bare)));
    assert_eq!(key_named("home"), Some((Key::Home, Held::Bare)));
    assert_eq!(key_named("End"), Some((Key::End, Held::Bare)));
    assert_eq!(key_named("pgdn"), Some((Key::PageDown, Held::Bare)));
    assert_eq!(key_named(","), Some((Key::Character(","), Held::Bare)));
    assert_eq!(key_named("N"), Some((Key::Character("N"), Held::Bare)));
    assert_eq!(
        key_named("shift-right"),
        Some((Key::ArrowRight, Held::Shift))
    );
    assert_eq!(key_named("Shift+Up"), Some((Key::ArrowUp, Held::Shift)));
    assert_eq!(key_named("shift-tab"), Some((Key::Tab, Held::Shift)));
    assert_eq!(
        key_named("shift-x"),
        None,
        "a character carries its own shift"
    );
    assert_eq!(
        key_named("shift-space"),
        None,
        "the space bar is a character"
    );
    for unread in ["", "ctrl-", "spacebar", "f13", "ab", "é"] {
        assert_eq!(key_named(unread), None, "{unread}");
    }
}

/// An entry stands in for every key the table gave the line, and reaches
/// whoever the table's did.
#[test]
fn an_entry_replaces_its_commands_keys() {
    let (keymap, remarks) = Keymap::with_overrides(&[entry("playback-toggle", &["k", "ctrl-k"])]);
    assert_eq!(remarks, []);

    assert_eq!(
        runs(&keymap, Key::Character("k"), Held::Bare, Holder::Reader),
        Some("playback-toggle")
    );
    assert_eq!(
        runs(&keymap, Key::Character("k"), Held::Ctrl, Holder::Reader),
        Some("playback-toggle")
    );
    assert_eq!(
        runs(&keymap, Key::Character(" "), Held::Bare, Holder::Reader),
        None
    );
    assert_eq!(
        runs(&keymap, Key::Character("k"), Held::Bare, Holder::Jobs),
        None
    );
    assert_eq!(keymap.key_for("playback-toggle").as_deref(), Some("k"));
}

/// A line bound under several guards keeps every guard for its new key.
#[test]
fn a_new_key_reaches_everyone_the_old_one_did() {
    let (keymap, remarks) = Keymap::with_overrides(&[entry("help-open", &["h"])]);
    assert_eq!(remarks, []);
    for holder in [Holder::Reader, Holder::Contents, Holder::Jobs] {
        assert_eq!(
            runs(&keymap, Key::Character("h"), Held::Bare, holder),
            Some("help-open"),
            "{holder:?}"
        );
    }
}

#[test]
fn an_unknown_command_or_key_leaves_the_entry_out() {
    let (keymap, remarks) = Keymap::with_overrides(&[
        entry("fly-away", &["f"]),
        entry("playback-toggle", &["k", "hyper-k"]),
        entry("focus-move up", &["j"]),
    ]);
    assert_eq!(
        remarks,
        [
            Remark::UnknownCommand("fly-away".to_owned()),
            Remark::UnreadKey {
                command: "playback-toggle".to_owned(),
                key: "hyper-k".to_owned(),
            },
        ]
    );
    assert_eq!(
        runs(&keymap, Key::Character(" "), Held::Bare, Holder::Reader),
        Some("playback-toggle")
    );
    assert_eq!(
        runs(&keymap, Key::Character("j"), Held::Bare, Holder::Reader),
        Some("focus-move up")
    );
}

/// Two commands on one key for one holder is a conflict, and the key
/// stays with the one the table reaches first; for holders apart it is
/// no conflict at all.
#[test]
fn a_key_two_commands_claim_for_one_holder_is_kept_by_the_first() {
    let (keymap, remarks) = Keymap::with_overrides(&[entry("playback-toggle", &["t"])]);
    assert_eq!(
        remarks,
        [Remark::Conflict {
            command: "playback-toggle".to_owned(),
            key: "t".to_owned(),
            kept: "contents-toggle",
        }]
    );
    assert_eq!(
        runs(&keymap, Key::Character("t"), Held::Bare, Holder::Reader),
        Some("contents-toggle")
    );

    let (_, apart) = Keymap::with_overrides(&[entry("job-start", &["t"])]);
    assert_eq!(apart, []);
}

/// A sentence has no line of its own in the table: the arrow that strides
/// is what it is bound through, so that is the line an entry gives a key.
#[test]
fn a_sentence_is_given_a_key_through_the_arrow_that_strides() {
    let (keymap, remarks) = Keymap::with_overrides(&[
        entry("sentence-next", &["h"]),
        entry("focus-stride right", &["alt-right", "h"]),
    ]);

    assert_eq!(
        remarks,
        [Remark::UnknownCommand("sentence-next".to_owned())]
    );
    assert_eq!(
        runs(&keymap, Key::Character("h"), Held::Bare, Holder::Reader),
        Some("focus-stride right")
    );
    assert_eq!(
        runs(&keymap, Key::ArrowRight, Held::Alt, Holder::Reader),
        Some("focus-stride right")
    );
}

/// The palette is how every command stays in reach, so its key survives
/// both a new key of its own and another command's claim on it.
#[test]
fn the_palette_always_keeps_its_key() {
    let (keymap, remarks) =
        Keymap::with_overrides(&[entry("quit", &["f1"]), entry("palette-open", &["ctrl-p"])]);
    assert!(
        matches!(&remarks[..], [Remark::Conflict { command, kept: "palette-open", .. }] if command == "quit"),
        "{remarks:?}"
    );
    for holder in Holder::ALL {
        assert_eq!(
            runs(&keymap, Key::F1, Held::Bare, holder),
            Some("palette-open"),
            "{holder:?}"
        );
    }
    assert_eq!(
        runs(&keymap, Key::Character("p"), Held::Ctrl, Holder::Reader),
        Some("palette-open")
    );
    assert_eq!(
        runs(&keymap, Key::Character("/"), Held::Bare, Holder::Reader),
        None
    );
}

/// Esc closes an overlay whatever command a reader gives it to: the close
/// has it first, and that command is told it lost it.
#[test]
fn escape_given_to_another_command_still_closes_every_overlay() {
    let closed_by = |keymap: &Keymap| {
        Holder::ALL
            .map(|holder| runs(keymap, Key::Escape, Held::Bare, holder) == Some("overlay-close"))
    };
    let shipped = closed_by(&Keymap::default());
    assert!(shipped.contains(&true));

    for line in bindings().iter().map(|binding| binding.line) {
        if line == "overlay-close" {
            continue;
        }
        let (keymap, _) = Keymap::with_overrides(&[entry(line, &["esc"])]);
        assert_eq!(closed_by(&keymap), shipped, "{line}");
    }
    let (_, remarks) = Keymap::with_overrides(&[entry("job-pause", &["esc"])]);
    assert_eq!(
        remarks,
        [Remark::Conflict {
            command: "job-pause".to_owned(),
            key: "Esc".to_owned(),
            kept: "overlay-close",
        }]
    );
}

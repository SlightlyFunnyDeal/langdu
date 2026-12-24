use rust_i18n::t;

use super::{BINDINGS, Held, Holder, Key, LOOKING, READING, When, spelled};
use crate::common::command::argument::Direction;
use crate::common::command::candidates;

/// The whole point of the table: a key cannot claim to run something
/// that is not there, and cannot hand it a line it would refuse.
#[test]
fn every_binding_names_a_command_it_can_run() {
    for binding in BINDINGS {
        let (command, args) = binding
            .command()
            .unwrap_or_else(|| panic!("{} names no command", binding.line));

        assert_eq!(
            command.refusal_for(&args),
            None,
            "{} is not something {} accepts",
            binding.line,
            command.name
        );
    }
}

/// An argument a binding writes has to be one its command knows, a
/// misspelt one being a key that refuses rather than acts. The
/// completion list is where what a command knows is written down.
#[test]
fn every_argument_a_binding_writes_is_one_its_command_offers() {
    for binding in BINDINGS {
        let (spec, args) = binding.command().expect("a binding names a command");

        for (at, param) in spec.params.iter().enumerate() {
            let Some(written) = args.positional(at) else {
                continue;
            };
            let offered = candidates(param.source);
            assert!(
                offered.is_empty() || offered.contains(&written),
                "{} writes {written}, which <{}> does not offer",
                binding.line,
                param.name
            );
        }
    }
}

/// The arrows are the bindings that write one, and every direction
/// there is should be reachable by a key.
#[test]
fn an_arrow_is_bound_for_every_direction() {
    let written = BINDINGS
        .iter()
        .filter(|binding| binding.line.starts_with("focus-move "))
        .count();

    assert_eq!(written, Direction::SPELLINGS.len());
}

/// Esc closes whatever holds the keyboard, the page's card among them, so
/// a new holder cannot go without a way out.
#[test]
fn escape_closes_whatever_holds_the_keyboard() {
    for holder in Holder::ALL {
        let is_closed = BINDINGS.iter().any(|binding| {
            binding.key == Key::Escape && binding.held == Held::Bare && binding.when.allows(holder)
        });
        assert!(is_closed, "{holder:?}");
    }
}

/// A plain letter types into a box that holds the keyboard rather than
/// commanding the reader behind it, which is why the table is filtered
/// before it is matched.
#[test]
fn a_reader_binding_does_not_reach_a_box_holding_the_keyboard() {
    assert!(READING.allows(Holder::Reader));
    assert!(!READING.allows(Holder::Import));
    assert!(When::Always.allows(Holder::Import));
    assert!(!LOOKING.allows(Holder::Import));
    assert!(!LOOKING.allows(Holder::Palette));
    assert!(!LOOKING.allows(Holder::Help));
    assert!(!LOOKING.allows(Holder::Confirm));
}

/// A key is written the way a reader finds it on the keyboard, and a
/// chord on a letter names the capital printed there. The space bar is
/// named in the reader's language, which is left as the other tests set
/// it: the locale is one for the whole process.
#[test]
fn a_key_is_spelled_as_it_is_pressed() {
    assert_eq!(spelled(&Key::Character("s"), Held::Ctrl), "Ctrl+S");
    assert_eq!(spelled(&Key::Character("/"), Held::Bare), "/");
    assert_eq!(spelled(&Key::Character(" "), Held::Bare), t!("key.space"));
    assert_eq!(spelled(&Key::ArrowUp, Held::Ctrl), "Ctrl+↑");
    assert_eq!(spelled(&Key::ArrowUp, Held::Alt), "Alt+↑");
    assert_eq!(spelled(&Key::Character("x"), Held::Alt), "Alt+X");
    assert_eq!(spelled(&Key::ArrowRight, Held::Shift), "Shift+→");
    assert_eq!(spelled(&Key::PageDown, Held::Bare), "PgDn");
    assert_eq!(spelled(&Key::Escape, Held::Bare), "Esc");
}

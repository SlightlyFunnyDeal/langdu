//! The system clipboard is the window's only one: Ctrl+V pastes it as a
//! terminal's bracketed paste does, into whatever holds the keyboard, and
//! what a field copies is written to it, as a terminal serves the copy.

use std::sync::mpsc::TryRecvError;

use bevy_app::{App, Last, PreUpdate};
use bevy_clipboard::Clipboard;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, IntoScheduleConfigs, Local, Res, ResMut};
use bevy_input::InputSystems;
use bevy_input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy_input_focus::{InputFocus, InputFocusSystems};
use plurimus::input::{HeldModifiers, KeyModifiers, PasteMessage};
use plurimus::terminal::{ClipboardTarget, LastCopied, RequestSystems, TerminalRequest};

use crate::ui::chrome::open::clipboard::{Clipboard as Reads, PATIENCE};
use crate::ui::queue::tasks::Owed;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PreUpdate,
        paste_the_clipboard
            .after(InputSystems)
            .before(InputFocusSystems::Dispatch),
    );
    app.add_systems(
        Last,
        (copy_to_the_clipboard, forget_the_echo).after(RequestSystems::Echo),
    );
}

/// What a paste is asked for with: the command key and V, as upstream's
/// field reads them.
const PASTE_HELD: KeyModifiers = if cfg!(target_os = "macos") {
    KeyModifiers::none().with_super_key(true)
} else {
    KeyModifiers::none().with_ctrl(true)
};

/// Whether `input` asks for a paste: V by its character, or by its key on
/// a layout whose V types none.
fn is_paste(input: &KeyboardInput, held: KeyModifiers) -> bool {
    let is_v = match &input.logical_key {
        Key::Character(typed) if typed.is_ascii() => typed.eq_ignore_ascii_case("v"),
        Key::Character(_) => input.key_code == KeyCode::KeyV,
        _ => false,
    };
    is_v && held == PASTE_HELD && input.state.is_pressed()
}

/// A paste asked for, and what held the keyboard then.
struct Pasting {
    reading: Owed<Result<String, String>>,
    into: Option<Entity>,
}

/// Pastes what the clipboard holds once it has been read, in the frame it
/// is asked for wherever the answer is prompt. One that comes after the
/// keyboard has gone elsewhere is dropped, being meant for what had it.
fn paste_the_clipboard(
    (mut keys, held): (MessageReader<KeyboardInput>, HeldModifiers),
    (clipboard, focus): (Res<Reads>, Res<InputFocus>),
    mut standing: Local<Option<Pasting>>,
    mut pastes: MessageWriter<PasteMessage>,
) {
    let held = held.get();
    let is_asked = keys
        .read()
        .fold(false, |is_asked, input| is_asked | is_paste(input, held));
    if is_asked {
        let into = focus.get();
        *standing = (clipboard.read().ok()).map(|reading| Pasting { reading, into });
    }
    let Some(pasting) = standing.as_ref() else {
        return;
    };
    let heard = if is_asked {
        pasting.reading.heard_within(PATIENCE)
    } else {
        pasting.reading.heard()
    };
    if matches!(heard, Err(TryRecvError::Empty)) {
        return;
    }
    if let Ok(Ok(text)) = heard
        && pasting.into == focus.get()
    {
        pastes.write(PasteMessage(text));
    }
    *standing = None;
}

/// Each copy a widget asks the terminal for, written to the system
/// clipboard instead.
fn copy_to_the_clipboard(
    mut requests: MessageReader<TerminalRequest>,
    mut clipboard: ResMut<Clipboard>,
) {
    for request in requests.read() {
        let TerminalRequest::CopyToClipboard {
            content,
            destination: ClipboardTarget::Clipboard,
        } = request
        else {
            continue;
        };
        if let Err(error) = clipboard.set_text(content.as_str()) {
            tracing::warn!(
                "copying {} characters failed: {error}",
                content.chars().count()
            );
        }
    }
}

/// Forgets what plurimus echoed of a copy, which a field's own paste would
/// insert beside the system clipboard's: in the window that is the only
/// copy there is.
fn forget_the_echo(mut copied: ResMut<LastCopied>) {
    if copied.0.is_some() {
        copied.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::prelude::Entity;

    use bevy_input::ButtonState;

    use super::*;

    fn pressed(logical_key: Key, key_code: KeyCode) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    fn typed(character: char) -> Key {
        Key::Character(character.to_string().into())
    }

    #[test]
    fn v_under_the_command_key_asks_for_a_paste_on_any_layout() {
        let v = pressed(typed('v'), KeyCode::KeyV);

        assert!(is_paste(&v, PASTE_HELD));
        assert!(!is_paste(&v, KeyModifiers::none()));
        assert!(is_paste(&pressed(typed('м'), KeyCode::KeyV), PASTE_HELD));
        assert!(!is_paste(&pressed(typed('c'), KeyCode::KeyC), PASTE_HELD));
        let released = KeyboardInput {
            state: ButtonState::Released,
            ..v
        };
        assert!(!is_paste(&released, PASTE_HELD));
    }
}

//! The keyboard as a terminal reports it, written into the message queue.

use bevy_app::App;
use bevy_ecs::prelude::In;
use bevy_input::ButtonState;
use bevy_input::keyboard::Key;
use plurimus::input::{KeyModifiers, TerminalInput};

/// The key a character is typed as.
pub fn character(typed: char) -> Key {
    Key::Character(typed.encode_utf8(&mut [0; 4]).into())
}

/// A key pressed and released with no modifiers, ticking after each.
pub fn press_key(app: &mut App, key: Key) {
    press_key_state(app, key.clone(), ButtonState::Pressed);
    press_key_state(app, key, ButtonState::Released);
}

/// Keys pressed and released between two ticks, as a script typing into a
/// terminal delivers them.
pub fn press_burst(app: &mut App, keys: impl IntoIterator<Item = Key>) {
    for key in keys {
        write_key_state(app, key.clone(), ButtonState::Pressed);
        write_key_state(app, key, ButtonState::Released);
    }
    app.update();
}

/// A chord under control: Ctrl's own key down, the key down and up under
/// it, then Ctrl up, ticking after each.
///
/// A test app claims every capability, where a held modifier follows its
/// own key rather than the bits a press carries, so a chord that wrote the
/// bits alone would never be seen as modified.
pub fn press_chord(app: &mut App, key: Key) {
    press_under(app, Key::Control, key);
}

/// A key under Alt, held the way a chord holds Ctrl.
pub fn press_alted(app: &mut App, key: Key) {
    press_under(app, Key::Alt, key);
}

/// `key` down and up while `modifier`'s own key is held.
pub(super) fn press_under(app: &mut App, modifier: Key, key: Key) {
    press_key_state(app, modifier.clone(), ButtonState::Pressed);
    press_key(app, key);
    press_key_state(app, modifier, ButtonState::Released);
}

/// A key held down: pressed, repeated `repeats` times as a terminal that
/// reports a held key repeats it, and released, ticking after each.
pub fn hold_key(app: &mut App, key: Key, repeats: usize) {
    press_key_state(app, key.clone(), ButtonState::Pressed);
    for _ in 0..repeats {
        app.world_mut()
            .run_system_cached_with(write_repeat, key.clone())
            .expect("the sink runs against the terminal plugin's resources");
        app.update();
    }
    press_key_state(app, key, ButtonState::Released);
}

/// A key held down, as [`hold_key`] holds one, while `modifier`'s own key
/// is held.
pub fn hold_under(app: &mut App, modifier: Key, key: Key, repeats: usize) {
    press_key_state(app, modifier.clone(), ButtonState::Pressed);
    hold_key(app, key, repeats);
    press_key_state(app, modifier, ButtonState::Released);
}

fn write_repeat(In(key): In<Key>, mut input: TerminalInput) {
    input.key(key, ButtonState::Pressed, true, KeyModifiers::default());
}

fn press_key_state(app: &mut App, key: Key, state: ButtonState) {
    write_key_state(app, key, state);
    app.update();
}

fn write_key_state(app: &mut App, key: Key, state: ButtonState) {
    app.world_mut()
        .run_system_cached_with(write_key, (key, state))
        .expect("the sink runs against the terminal plugin's resources");
}

/// What a backend reports for one key, through one cached sink.
fn write_key(In((key, state)): In<(Key, ButtonState)>, mut input: TerminalInput) {
    input.key(key, state, false, KeyModifiers::default());
}

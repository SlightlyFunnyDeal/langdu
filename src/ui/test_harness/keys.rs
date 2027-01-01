//! Keys as a terminal reports them where one tick or one press is not enough:
//! several between two ticks, and one held down.

use bevy_app::App;
use bevy_ecs::prelude::In;
use bevy_input::ButtonState;
use bevy_input::keyboard::Key;
use plurimus::input::{KeyModifiers, TerminalInput};
use plurimus::testing::{write_key, write_repeat};

/// Keys pressed and released between two ticks, as a script typing into a
/// terminal delivers them.
pub fn press_burst(app: &mut App, keys: impl IntoIterator<Item = Key>) {
    for key in keys {
        write_key(app, key.clone());
        write_release(app, key);
    }
    app.update();
}

/// A key held down: pressed, repeated `repeats` times as a terminal that
/// reports a held key repeats it, and released, ticking after each.
pub fn hold_key(app: &mut App, key: Key, repeats: usize) {
    write_key(app, key.clone());
    app.update();
    for _ in 0..repeats {
        write_repeat(app, key.clone());
        app.update();
    }
    write_release(app, key);
    app.update();
}

/// A key held down, as [`hold_key`] holds one, while `modifier`'s own key
/// is held.
pub fn hold_under(app: &mut App, modifier: Key, key: Key, repeats: usize) {
    write_key(app, modifier.clone());
    app.update();
    hold_key(app, key, repeats);
    write_release(app, modifier);
    app.update();
}

/// Queues a key's release, which `plurimus::testing` has only as the end of a
/// whole press.
fn write_release(app: &mut App, key: Key) {
    app.world_mut()
        .run_system_cached_with(release, key)
        .expect("the sink runs against the terminal plugin's resources");
}

fn release(In(key): In<Key>, mut input: TerminalInput) {
    input.key(key, ButtonState::Released, false, KeyModifiers::none());
}

//! Keys as the terminal spells them, so a binding means one key in both
//! skins: winit names Space where a terminal types it.

use bevy_app::{App, PreUpdate};
use bevy_ecs::message::MessageMutator;
use bevy_ecs::prelude::IntoScheduleConfigs;
use bevy_input::InputSystems;
use bevy_input::keyboard::{Key, KeyboardInput};

pub fn plugin(app: &mut App) {
    app.add_systems(PreUpdate, spell_as_typed.before(InputSystems));
}

fn spell_as_typed(mut keys: MessageMutator<KeyboardInput>) {
    for input in keys.read() {
        if input.logical_key == Key::Space {
            input.logical_key = Key::Character(" ".into());
        }
    }
}

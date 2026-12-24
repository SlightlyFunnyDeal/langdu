//! Where each command's system ended up, and the one path a run goes down.
//!
//! A key, and later a typed line, resolve to the same entry and run the
//! same system, so a new way of asking is not a new way of doing.

use std::collections::HashMap;

use crate::common::command::{Args, COMMANDS, CommandSpec, Outcome, parsed};
use bevy_ecs::prelude::{Commands, Resource, World};
use bevy_ecs::system::{In, SystemId};

use crate::ui::chrome::command::actions::action_for;
use crate::ui::chrome::command::state::Available;
use crate::ui::chrome::toast::Toasts;

/// The system each command registered, by the name the shared table calls
/// it - which is what a key writes and what the palette submits, so
/// nothing here holds a position anything else has to keep true.
#[derive(Resource)]
pub struct Registry(HashMap<&'static str, SystemId<In<Args>, Outcome>>);

impl Registry {
    /// Runs `command` with `args`, next time commands are applied.
    ///
    /// Queued as one exclusive step so that the refusal a run answers with
    /// is delivered in the same breath it was produced, rather than being
    /// a state the screen could be drawn in the middle of.
    pub fn run(&self, commands: &mut Commands, command: &'static CommandSpec, args: Args) {
        // Every command in the table was registered, which is what
        // `register_commands` refuses to finish without.
        let Some(system) = self.0.get(command.name).copied() else {
            return;
        };

        commands.queue(move |world: &mut World| {
            if let Some(reason) = refusal_before_running(world, command, &args) {
                world.resource_mut::<Toasts>().warn(reason);
                return;
            }
            if let Ok(Outcome::Refused(reason)) = world.run_system_with(system, args) {
                world.resource_mut::<Toasts>().warn(reason);
            }
        });
    }
}

impl Registry {
    /// Runs `line`, written as it would be typed, if it names a command.
    pub fn run_line(&self, commands: &mut Commands, line: &str) {
        if let Some((command, args)) = parsed(line) {
            self.run(commands, command, args);
        }
    }
}

/// Why the run should not happen at all, if it should not.
///
/// What is asked of every command is checked here rather than at the head
/// of each one: whether the line it was given fits its signature, and
/// whether the reader holds what it needs. A command's system is therefore
/// reached only when both are already true.
fn refusal_before_running(
    world: &World,
    command: &'static CommandSpec,
    args: &Args,
) -> Option<String> {
    command
        .refusal_for(args)
        .or_else(|| world.resource::<Available>().unmet(command.requires))
}

/// Registers every command's system and inserts the [`Registry`].
///
/// # Panics
///
/// If a command in the shared table has nothing here to run it, which the
/// test beside the action table is what keeps from happening.
pub fn register_commands(world: &mut World) {
    let systems = COMMANDS
        .iter()
        .map(|spec| {
            let action = action_for(spec.name)
                .unwrap_or_else(|| panic!("{} is a command nothing here runs", spec.name));
            (spec.name, action(world))
        })
        .collect();
    world.insert_resource(Registry(systems));
}

//! Leaving the reader.

use bevy_app::AppExit;
use bevy_ecs::prelude::{MessageWriter, Res, ResMut, World};
use bevy_ecs::system::In;
use rust_i18n::t;

use crate::common::command::{Args, Outcome};
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::news::Saving;
use crate::ui::queue::tasks::{Task, Tasks};

/// Leaves the reader, asking first while any task is still running, since
/// leaving stops it, and naming what is, with the saves waiting their turn.
pub fn quit(
    _: In<Args>,
    mut exit: MessageWriter<AppExit>,
    tasks: Res<Tasks>,
    saving: Res<Saving>,
    mut confirm: ResMut<Confirm>,
) -> Outcome {
    let running: Vec<String> = tasks.running().map(Task::kind_label).collect();
    if running.is_empty() {
        exit.write(AppExit::Success);
        return Outcome::Done;
    }
    confirm.ask(
        t!("confirm.quit.title"),
        message(&running.join(&t!("list.separator")), saving.waiting()),
        t!("confirm.quit.primary"),
        |world: &mut World| {
            world.write_message(AppExit::Success);
        },
    );
    Outcome::Done
}

/// The question's message: what is `running`, and how many saves are
/// `waiting` behind it, which leaving drops too.
fn message(running: &str, waiting: usize) -> String {
    match waiting {
        0 => t!("confirm.quit.message", running = running),
        1 => t!("confirm.quit.waiting.one", running = running, count = 1),
        n => t!("confirm.quit.waiting.other", running = running, count = n),
    }
    .into_owned()
}

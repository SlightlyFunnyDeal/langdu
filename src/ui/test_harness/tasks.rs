//! The tasks board as a test reads it, and the work a test puts on it.

use std::sync::mpsc::Sender;

use crate::reader::Book;
use bevy_app::App;

use crate::ui::book::fetch::Fetching;
use crate::ui::queue::tasks::{Task, Tasks};

/// Every task's row, as the board draws it: what it is, where it stands,
/// and how far it has got.
pub fn task_rows(app: &App) -> Vec<[String; 4]> {
    app.world()
        .resource::<Tasks>()
        .rows()
        .map(Task::cells)
        .collect()
}

/// A fetch of `url` standing in flight, answered by whatever the returned
/// end sends, which is what the thread would have done.
pub fn fetching(app: &mut App, url: &str) -> Sender<Result<Book, String>> {
    let world = app.world_mut();
    let (fetching, says) = Fetching::standing(url, &mut world.resource_mut::<Tasks>());
    world.insert_resource(fetching);
    says
}

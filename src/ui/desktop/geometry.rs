//! Where the window was left and how large, kept in the state directory so
//! the next window opens there. A platform that keeps windows where it
//! likes - Wayland - reports no position, and is given none back.

use std::path::{Path, PathBuf};

use bevy_app::{App, AppExit, Last};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Res, Resource, Single, With};
use bevy_math::IVec2;
use bevy_window::{PrimaryWindow, Window, WindowPosition};

/// The file under the state directory.
const FILE: &str = "window";

/// The directory the window's geometry is kept in; none, as under a test,
/// keeps nothing.
#[derive(Debug, Resource)]
pub struct KeptIn(pub PathBuf);

pub fn plugin(app: &mut App) {
    app.add_systems(Last, keep_on_exit);
}

/// A window's logical size, and its position where the platform gave one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    width: u32,
    height: u32,
    position: Option<IVec2>,
}

impl Geometry {
    /// What the file under `dir` holds, if it is there and reads.
    pub fn read(dir: &Path) -> Option<Self> {
        Self::parsed(&std::fs::read_to_string(dir.join(FILE)).ok()?)
    }

    /// `text` as `width height`, then `x y` where a position was kept.
    fn parsed(text: &str) -> Option<Self> {
        let numbers: Vec<i32> = text
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let (width, height, position) = match numbers[..] {
            [width, height] => (width, height, None),
            [width, height, x, y] => (width, height, Some(IVec2::new(x, y))),
            _ => return None,
        };
        Some(Self {
            width: u32::try_from(width).ok()?,
            height: u32::try_from(height).ok()?,
            position,
        })
    }

    fn written(self) -> String {
        match self.position {
            Some(at) => format!("{} {} {} {}\n", self.width, self.height, at.x, at.y),
            None => format!("{} {}\n", self.width, self.height),
        }
    }

    /// `window` as it stands.
    fn of(window: &Window) -> Self {
        let size = window.resolution.size().round();
        Self {
            width: size.x as u32,
            height: size.y as u32,
            position: match window.position {
                WindowPosition::At(at) => Some(at),
                _ => None,
            },
        }
    }

    /// Opens `window` at this size and position, no smaller than its floor.
    pub fn restore(self, window: &mut Window) {
        let floor = &window.resize_constraints;
        let width = (self.width as f32).max(floor.min_width);
        let height = (self.height as f32).max(floor.min_height);
        window.resolution = (width as u32, height as u32).into();
        if let Some(at) = self.position {
            window.position = WindowPosition::At(at);
        }
    }
}

/// Keeps the window's geometry as the reader leaves; a window that cannot
/// be kept opens at its default next time, which is nothing to say.
fn keep_on_exit(
    mut exits: MessageReader<AppExit>,
    window: Single<&Window, With<PrimaryWindow>>,
    kept_in: Option<Res<KeptIn>>,
) {
    let Some(KeptIn(dir)) = kept_in.as_deref() else {
        return;
    };
    if exits.read().next().is_none() {
        return;
    }
    let written = Geometry::of(&window).written();
    let kept = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(FILE), written));
    if let Err(why) = kept {
        tracing::warn!("the window's place was not kept: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_geometry_reads_back_as_it_was_written() {
        let placed = Geometry {
            width: 1280,
            height: 800,
            position: Some(IVec2::new(-20, 40)),
        };
        let unplaced = Geometry {
            position: None,
            ..placed
        };

        assert_eq!(Geometry::parsed(&placed.written()), Some(placed));
        assert_eq!(Geometry::parsed(&unplaced.written()), Some(unplaced));
        assert_eq!(Geometry::parsed("1280"), None);
        assert_eq!(Geometry::parsed("-1 800"), None);
    }

    /// A window kept at one zoom opens no smaller than the next one's floor.
    #[test]
    fn a_kept_window_opens_no_smaller_than_its_floor() {
        let mut window = Window::default();
        window.resize_constraints.min_width = 640.0;
        window.resize_constraints.min_height = 480.0;
        let kept = Geometry {
            width: 300,
            height: 900,
            position: None,
        };

        kept.restore(&mut window);

        assert_eq!(window.resolution.size(), bevy_math::Vec2::new(640.0, 900.0));
    }

    /// Leaving writes the window where it is kept, and reads back.
    #[test]
    fn leaving_keeps_the_window_where_it_is_told() {
        use bevy_ecs::system::RunSystemOnce;
        use bevy_ecs::world::World;

        let dir = crate::ui::test_harness::temp_dir("geometry");
        let mut world = World::new();
        world.init_resource::<bevy_ecs::message::Messages<AppExit>>();
        world.insert_resource(KeptIn(dir.clone()));
        let window = Window {
            resolution: (900, 700).into(),
            ..Window::default()
        };
        world.spawn((window, PrimaryWindow));
        world.write_message(AppExit::Success);

        world
            .run_system_once(keep_on_exit)
            .expect("the keeper runs");

        let kept = Geometry::read(&dir).expect("the window was kept");
        assert_eq!((kept.width, kept.height), (900, 700));
    }
}

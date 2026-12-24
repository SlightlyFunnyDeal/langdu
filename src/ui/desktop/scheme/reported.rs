//! What Windows or macOS prefers, which winit reports by itself.

use bevy_app::{App, PreUpdate};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Local, ResMut, Single, With};
use bevy_window::{PrimaryWindow, Window, WindowThemeChanged};

use crate::ui::settings::Preferences;

pub fn plugin(app: &mut App) {
    app.add_systems(PreUpdate, follow_reported);
}

/// Takes the look the window opened under, and each change of it after.
///
/// bevy fills `window_theme` as it makes the window and leaves it at that,
/// so it counts only until something was reported. It is read and never
/// written: winit reports no change to a window whose look was set.
fn follow_reported(
    mut changes: MessageReader<WindowThemeChanged>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut was_reported: Local<bool>,
    mut preferences: ResMut<Preferences>,
) {
    let turned_to = changes.read().last().map(|change| change.theme);
    let opened_under = window.window_theme.filter(|_| !*was_reported);
    if let Some(prefers) = turned_to.or(opened_under) {
        *was_reported = true;
        Preferences::see_desktop(&mut preferences, prefers);
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::prelude::Entity;
    use bevy_window::WindowTheme;

    use super::*;
    use crate::ui::chrome::theme::Palette;
    use crate::ui::desktop::tests::scheme::{dark, in_a_window, light};

    fn palette(app: &mut App) -> Palette {
        app.update();
        app.world().resource::<Preferences>().palette()
    }

    /// The window's own field stays at what it opened under, and a change
    /// reported after is not undone by it.
    #[test]
    fn a_change_reported_outlasts_what_the_window_opened_under() {
        let mut app = App::new();
        app.add_message::<WindowThemeChanged>();
        app.insert_resource(in_a_window());
        let window = Window {
            window_theme: Some(WindowTheme::Light),
            ..Window::default()
        };
        app.world_mut().spawn((window, PrimaryWindow));
        plugin(&mut app);
        assert_eq!(palette(&mut app), light(), "what it opened under");

        app.world_mut().write_message(WindowThemeChanged {
            window: Entity::PLACEHOLDER,
            theme: WindowTheme::Dark,
        });

        assert_eq!(palette(&mut app), dark(), "what was reported");
        assert_eq!(palette(&mut app), dark(), "a frame later");
    }
}

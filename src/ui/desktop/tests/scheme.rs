//! What `auto` comes to in a window, once the desktop has said what it
//! prefers.

use bevy_ecs::prelude::ResMut;
use bevy_ecs::system::RunSystemOnce;
use bevy_ecs::world::World;
use bevy_window::WindowTheme;

use super::{session_keeping, settings_file, windowed};
use crate::client::settings::ThemeName;
use crate::common::i18n::Locale;
use crate::ui::chrome::theme::{Palette, Theme};
use crate::ui::settings::{Preferences, Screen};
use crate::ui::test_harness::{fixture_session, fixture_settings, harness_dictionaries, settle};

pub fn light() -> Palette {
    Palette::named(ThemeName::Light, None)
}

pub fn dark() -> Palette {
    Palette::named(ThemeName::Dark, None)
}

/// Takes `prefers` in a system, since only one is handed a `ResMut`.
fn see(world: &mut World, prefers: WindowTheme) {
    let take = move |mut preferences: ResMut<Preferences>| {
        Preferences::see_desktop(&mut preferences, prefers);
    };
    world.run_system_once(take).expect("the system runs");
}

/// A window's preferences on `auto`, its desktop having said nothing.
pub fn in_a_window() -> Preferences {
    let mut preferences = fixture_session(None).preferences;
    preferences.draw_on(Screen::Window);
    preferences
}

#[test]
fn auto_is_what_the_desktop_prefers_in_a_window() {
    let mut world = World::new();
    world.insert_resource(in_a_window());

    for (prefers, comes_to) in [(WindowTheme::Light, light()), (WindowTheme::Dark, dark())] {
        see(&mut world, prefers);
        assert_eq!(world.resource::<Preferences>().palette(), comes_to);
    }
}

/// A terminal says its own ground, so its `auto` is that, whatever the
/// desktop prefers.
#[test]
fn auto_is_the_terminals_ground_in_a_terminal() {
    for (ground, prefers, comes_to) in [
        ("0;15", WindowTheme::Dark, light()),
        ("15;0", WindowTheme::Light, dark()),
    ] {
        let mut world = World::new();
        world.insert_resource(Preferences::new(
            fixture_settings(),
            None,
            harness_dictionaries(),
            Locale::En,
            Some(ground.to_owned()),
        ));
        see(&mut world, prefers);
        assert_eq!(
            world.resource::<Preferences>().palette(),
            comes_to,
            "{ground}"
        );
    }
}

/// The page turns with the desktop, unless the reader picked a look.
#[test]
fn a_page_turns_with_the_desktop_only_on_auto() {
    for (name, comes_to) in [(ThemeName::Auto, light()), (ThemeName::Dark, dark())] {
        let mut app = windowed(session_keeping(&settings_file("scheme"), name));
        settle(&mut app);

        see(app.world_mut(), WindowTheme::Light);
        settle(&mut app);

        assert_eq!(
            *app.world().resource::<Theme>(),
            comes_to.theme(),
            "{name:?}"
        );
    }
}

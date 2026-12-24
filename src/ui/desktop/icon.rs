//! The icon Windows draws in the window's title bar and in the taskbar: the
//! one built into the program, which winit leaves off the windows it opens.

use bevy_app::{App, Update};
use bevy_ecs::message::MessageReader;
use bevy_ecs::system::NonSendMarker;
use bevy_window::WindowCreated;
use bevy_winit::WINIT_WINDOWS;
use winit::platform::windows::{IconExtWindows, WindowExtWindows};
use winit::window::Icon;

/// The id winresource files the icon under, in `build.rs`.
const BUILT_IN: u16 = 1;

/// Puts the icon on each window as it opens.
pub fn install(app: &mut App) {
    app.add_systems(Update, put_on);
}

// winit's windows are the main thread's, which the marker keeps this on.
fn put_on(mut opened: MessageReader<WindowCreated>, _main_thread: NonSendMarker) {
    for opened in opened.read() {
        let icon = match Icon::from_resource(BUILT_IN, None) {
            Ok(icon) => icon,
            Err(why) => {
                tracing::warn!(%why, "the window has no icon");
                continue;
            }
        };
        WINIT_WINDOWS.with_borrow(|windows| {
            if let Some(window) = windows.get_window(opened.window) {
                window.set_window_icon(Some(icon.clone()));
                window.set_taskbar_icon(Some(icon));
            }
        });
    }
}

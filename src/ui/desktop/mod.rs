//! The reader in a window: bevy's own renderer drawing the shared tree on
//! a grid of cells, one glyph of a monospace face each, so whatever lays
//! itself out in cells lays out the same here.

mod cells;
mod clipboard;
mod faces;
mod geometry;
#[cfg(windows)]
mod icon;
mod ime;
mod inks;
mod keys;
mod pictures;
mod said;
mod say;
mod scheme;
mod strokes;
mod wheel;

use crate::common::command::other;
use std::sync::Arc;
use std::time::Duration;

use crate::client::device::watch_panics;
use crate::client::paths::state_dir;
use crate::reader::{Book, Reader};
use bevy_a11y::AccessibilityPlugin;
use bevy_app::{
    App, AppExit, Last, PanicHandlerPlugin, PreUpdate, Startup, TaskPoolPlugin, Update,
};
use bevy_asset::AssetPlugin;
use bevy_camera::{Camera2d, CameraPlugin, ClearColor};
use bevy_clipboard::ClipboardPlugin;
use bevy_color::Color;
use bevy_core_pipeline::CorePipelinePlugin;
use bevy_diagnostic::FrameCountPlugin;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Local, Res, ResMut};
use bevy_image::ImagePlugin;
use bevy_input::InputPlugin;
use bevy_mesh::MeshPlugin;
use bevy_render::RenderPlugin;
use bevy_render::settings::{Backends, PowerPreference, WgpuSettings};
use bevy_sprite_render::SpriteRenderPlugin;
use bevy_text::TextPlugin;
use bevy_time::TimePlugin;
use bevy_transform::TransformPlugin;
use bevy_ui::{IsDefaultUiCamera, UiPlugin};
use bevy_ui_render::UiRenderPlugin;
use bevy_window::{PresentMode, RequestRedraw, Window, WindowCloseRequested, WindowPlugin};
use bevy_winit::{EventLoopProxyWrapper, UpdateMode, WinitPlugin, WinitSettings, WinitUserEvent};
use plurimus::bevy_ui_widgets::UiWidgetsPlugins;
use rust_i18n::t;

use crate::client::wake::{wake_with, was_sent};
use crate::ui::app::{Session, Threads, build_on};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::open::add_open_at_start;
use crate::ui::chrome::settings::Sampling;
use crate::ui::chrome::theme::Theme;
use crate::ui::settings::{Preferences, Screen};
use crate::ui::voice::playback::Playing;
use crate::ui::voice::transport::Transport;

use self::cells::{cell_of, window_floor};
use self::geometry::{Geometry, KeptIn};

/// How long the window waits for input between frames while a sentence
/// sounds, which is how often the follow-along moves.
const BUSY_WAIT: Duration = Duration::from_millis(16);

/// How long it waits otherwise, unless a thread wakes it: how late what
/// goes by the clock, such as a message's end, may be noticed.
const IDLE_WAIT: Duration = Duration::from_millis(250);

/// How the window hands its frames to the display. `Fifo` waits for the
/// display to take each one, a second a frame while it sleeps, and every
/// system waits with it, the next sentence's start among them; `Mailbox`
/// replaces a frame not yet taken, and `pace_frames` paces them anyway.
/// macOS's Metal has no `Mailbox`, and Bevy's fallback there may tear.
#[cfg(not(target_os = "macos"))]
const PRESENTED: PresentMode = PresentMode::Mailbox;
#[cfg(target_os = "macos")]
const PRESENTED: PresentMode = PresentMode::Fifo;

/// Reads the faces the window draws in, ahead of opening one.
///
/// # Errors
///
/// None are built in and the pack of them does not read, said with its path.
pub fn load_faces() -> Result<(), String> {
    faces::loaded().map(|_| ())
}

/// Runs the reader in a window until it is quit.
///
/// # Panics
///
/// The faces do not read, which [`load_faces`] says ahead of this.
pub fn run(reader: Arc<Reader>, book: Option<Book>, threads: Threads, session: Session) -> AppExit {
    let zoom = session.preferences.settings().zoom;
    let kept_in = state_dir();
    let mut app = App::new();
    // No display's scale is known before there is a window; the first
    // frame sets the cell again by the one it opens on.
    add_window(
        &mut app,
        window_at(Geometry::read(&kept_in), cell_of(zoom, 1.0)),
    );
    let mut app = build_on(app, reader, book, threads, session);
    add_open_at_start(&mut app);
    dress(&mut app);
    let events = (**app.world().resource::<EventLoopProxyWrapper>()).clone();
    // Refused only once the loop has ended, with no frame left to wake.
    wake_with(move || {
        let _ = events.send_event(WinitUserEvent::WakeUp);
    });
    app.insert_resource(KeptIn(kept_in));
    app.run()
}

/// What a desktop knows the window by, Wayland's app id and X11's class:
/// the name its desktop entry and its icon are installed under.
const APP_ID: &str = "io.github.slightlyfunnydeal.langdu";

/// The window as it was left, or the smallest the reader is laid out in.
fn window_at(kept: Option<Geometry>, cell: bevy_math::Vec2) -> Window {
    let floor = window_floor(cell);
    let mut window = Window {
        title: t!("window.title").into_owned(),
        name: Some(APP_ID.into()),
        resolution: floor.as_uvec2().into(),
        present_mode: PRESENTED,
        ..Window::default()
    };
    cells::constrain(&mut window, floor);
    if let Some(kept) = kept {
        kept.restore(&mut window);
    }
    window
}

/// Bevy's window, renderer and text from the granular crates, beneath the
/// shared plugins: those add time, input and upstream's widgets only where
/// none are there yet, and these must come first to be the ones there.
fn add_window(app: &mut App, window: Window) {
    app.add_plugins(PanicHandlerPlugin);
    // After bevy's hook, so that this one wraps it, and before the plugins
    // that panic where there is no display or graphics device.
    watch_panics();
    app.add_plugins((
        TaskPoolPlugin::default(),
        FrameCountPlugin,
        TimePlugin,
        TransformPlugin,
        InputPlugin,
        WindowPlugin {
            primary_window: Some(window),
            close_when_requested: false,
            ..WindowPlugin::default()
        },
        AccessibilityPlugin,
        AssetPlugin::default(),
        WinitPlugin::default(),
        ClipboardPlugin,
    ));
    app.add_plugins((
        RenderPlugin {
            render_creation: drawn_on().into(),
            ..RenderPlugin::default()
        },
        ImagePlugin::default(),
        MeshPlugin,
        CameraPlugin,
        CorePipelinePlugin,
        SpriteRenderPlugin,
        TextPlugin,
        UiPlugin,
        UiRenderPlugin,
        UiWidgetsPlugins,
    ));
}

/// The low-power card through Vulkan, Metal or DX12, unless `WGPU_BACKEND`
/// or `WGPU_POWER_PREF` says otherwise: a grid of text needs no more, GL
/// wakes a sleeping second card by itself, and the larger card's memory is
/// left to Qwen3.
fn drawn_on() -> WgpuSettings {
    WgpuSettings {
        backends: Some(Backends::from_env().unwrap_or(Backends::PRIMARY)),
        power_preference: PowerPreference::from_env().unwrap_or(PowerPreference::LowPower),
        ..WgpuSettings::default()
    }
}

/// The window's look over the shared tree: the faces, the cells and the
/// theme's ground.
fn dress(app: &mut App) {
    faces::install(app);
    crate::ui::frames::say_first_in_window(app);
    dress_headless(app);
    #[cfg(target_os = "linux")]
    scheme::ask(app);
    #[cfg(windows)]
    icon::install(app);
    app.add_systems(Startup, spawn_camera);
    app.add_systems(Update, clear_to_the_ground);
    app.add_systems(Last, pace_frames);
    app.insert_resource(WinitSettings {
        focused_mode: UpdateMode::reactive_low_power(IDLE_WAIT),
        unfocused_mode: UpdateMode::reactive_low_power(IDLE_WAIT),
    });
}

/// What of the window's dress runs without a window to draw in, which is
/// what a headless test puts on.
fn dress_headless(app: &mut App) {
    app.world_mut()
        .resource_mut::<Preferences>()
        .draw_on(Screen::Window);
    cells::plugin(app);
    faces::plugin(app);
    keys::plugin(app);
    clipboard::plugin(app);
    geometry::plugin(app);
    ime::plugin(app);
    say::plugin(app);
    scheme::plugin(app);
    wheel::plugin(app);
    app.add_systems(PreUpdate, ask_on_close);
}

/// The window's camera draws its UI: the terminal camera is a bevy camera
/// too, at the same order, and draws nothing in a window.
fn spawn_camera(mut commands: Commands) {
    commands.spawn((Camera2d, IsDefaultUiCamera));
}

fn clear_to_the_ground(theme: Res<Theme>, mut clear: ResMut<ClearColor>) {
    if !theme.is_changed() {
        return;
    }
    if let Some(ground) = theme.ground {
        clear.0 = inks::window_color(ground.bg).unwrap_or(Color::NONE);
    }
}

/// Frames come quickly while a sentence sounds, or a sample waits for the
/// pick to have rested. Otherwise they come slowly, and what a thread sends
/// wakes the window for two: what it changed may be drawn only in the
/// second. Last in the frame, so the frame that starts any of them already
/// comes back quickly.
fn pace_frames(
    (transport, playing): (Res<Transport>, Res<Playing>),
    sampling: Res<Sampling>,
    mut winit: ResMut<WinitSettings>,
    mut redraw: MessageWriter<RequestRedraw>,
    mut was_sent_before: Local<bool>,
) {
    // Asked every frame, whatever else holds: it is what lets a send wake.
    let was_sent = was_sent();
    // Frames that each hear a send are paced, or they would come without a
    // pause; one alone is not, since a change of pace costs a frame itself.
    let is_flooded = std::mem::replace(&mut *was_sent_before, was_sent) && was_sent;
    // A reading with no clip yet waits on the voice's thread, which wakes it.
    let is_heard = transport.is_sounding() && playing.is_sounding();
    let is_busy = is_flooded || is_heard || sampling.is_waiting();
    if was_sent && !is_busy {
        redraw.write(RequestRedraw);
    }
    let mode = UpdateMode::reactive_low_power(if is_busy { BUSY_WAIT } else { IDLE_WAIT });
    if winit.focused_mode != mode {
        winit.focused_mode = mode;
        winit.unfocused_mode = mode;
    }
}

/// The window's close button asks what `quit` asks, so a running task is
/// not lost to it unasked.
fn ask_on_close(
    mut closing: MessageReader<WindowCloseRequested>,
    registry: Res<Registry>,
    mut commands: Commands,
) {
    if closing.read().next().is_some() {
        registry.run_line(&mut commands, other::QUIT.name);
    }
}

#[cfg(test)]
mod tests;

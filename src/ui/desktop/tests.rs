mod faces;
mod input;
mod pacing;
mod saying;
pub mod scheme;
mod sizes;
mod stacking;
mod starting;

use crate::client::settings::{Setting, Settings, ThemeName, Zoom};
use crate::common::i18n::Locale;
use bevy_clipboard::Clipboard;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{AnyOf, Entity, With, Without, World};
use bevy_input::ButtonState;
use bevy_input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy_ui::widget::Text;
use bevy_ui::{ComputedNode, UiGlobalTransform};
use bevy_window::{PrimaryWindow, RequestRedraw, WindowCloseRequested};
use plurimus::terminal::CellSize;

use super::cells::cell_of;
use super::faces::Faces;
use super::pictures::Pictured;
use super::say::SaidUnder;
use super::{APP_ID, dress_headless, spawn_camera, window_at};
use crate::common::keys::Holder;
use crate::common::text::as_book;
use crate::reader::{Book, Link};
use crate::ui::app::Session;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::layout::Slot;
use crate::ui::chrome::theme::{Palette, Theme};
use crate::ui::queue::jobs::Jobs;
use crate::ui::queue::tasks::{TaskKind, Tasks};
use crate::ui::reading::pictures::tests::{book_showing, decoded, halved};
use crate::ui::settings::Preferences;
use crate::ui::test_harness::fixture_book;
use crate::ui::test_harness::{
    change_setting, character, fixture_session, harness_dictionaries, has_quit, headless_app_on,
    holder, run_command, settle, target_of, temp_dir,
};
use bevy_app::{PostStartup, PostUpdate, Startup, TaskPoolPlugin};
use bevy_asset::AssetPlugin;
use bevy_camera::{CameraPlugin, NormalizedRenderTarget};
use bevy_diagnostic::FrameCountPlugin;
use bevy_image::{ImagePlugin, TextureAtlasPlugin};
use bevy_input::InputPlugin;
use bevy_math::Vec2;
use bevy_mesh::MeshPlugin;
use bevy_render::camera::camera_system;
use bevy_render::texture::ManualTextureViews;
use bevy_text::{TextPlugin, TextSpan};
use bevy_time::TimePlugin;
use bevy_transform::TransformPlugin;
use bevy_ui::UiPlugin;
use bevy_ui::widget::ImageNode;
use bevy_ui::{BackgroundColor, Node, Val};
use bevy_window::Ime;
use bevy_window::{WindowPlugin, WindowRef};
use plurimus::bevy_picking::pointer::{
    Location, PointerAction, PointerButton, PointerId, PointerInput,
};
use plurimus::bevy_ui_widgets::UiWidgetsPlugins;
use plurimus::ui::modal::ModalOpen;
use plurimus::ui::node::ComputedNodeRect;
use plurimus::widgets::file_picker;
use rust_i18n::t;

/// A session keeping its settings in a file of its own, with `theme`.
fn session_keeping(file: &std::path::Path, theme: ThemeName) -> Session {
    let settings = Settings {
        theme,
        ..crate::ui::test_harness::fixture_settings()
    };
    Session {
        preferences: Preferences::new(
            settings,
            Some(file.to_owned()),
            harness_dictionaries(),
            Locale::ZhHant,
            None,
        ),
        ..fixture_session(None)
    }
}

/// The window's dress and the messages the window's plugin would
/// register. The clipboard copied to is the system's wherever a display
/// offers one, so no test here copies.
fn dressed(app: &mut bevy_app::App) {
    app.init_resource::<Clipboard>();
    app.add_message::<WindowCloseRequested>();
    app.add_message::<RequestRedraw>();
    app.insert_resource(Faces::default());
    dress_headless(app);
}

fn settings_file(name: &str) -> std::path::PathBuf {
    temp_dir(name).join("config.toml")
}

/// Closing the window asks what `quit` asks while a task runs, rather
/// than dropping it.
#[test]
fn closing_the_window_with_a_task_running_asks_first() {
    let file = settings_file("close");
    let mut app = windowed(session_keeping(&file, ThemeName::Dark));
    app.world_mut()
        .resource_mut::<Tasks>()
        .start(TaskKind::Import {
            from: "/books/有聲.epub".into(),
        });
    let window = primary_window(&mut app);

    app.world_mut()
        .write_message(WindowCloseRequested { window });
    settle(&mut app);

    assert!(!has_quit(&app), "it closed without asking");
    assert!(app.world().resource::<Confirm>().is_asking());
    assert!(
        says(&mut app, "中斷"),
        "the question is drawn in the window"
    );
}

/// A display asleep takes no frames, and a window waiting for it to take
/// each one holds every system a second a frame, the next sentence's start
/// among them.
#[cfg(not(target_os = "macos"))]
#[test]
fn the_window_does_not_wait_for_the_display_to_take_a_frame() {
    let window = window_at(None, cell_of(Zoom::default(), 1.0));
    assert_eq!(window.present_mode, bevy_window::PresentMode::Mailbox);
}

/// A desktop matches the window to its entry, and so to its icon, by the app
/// id: the entry is named by it and gives it as the window's class.
#[test]
fn the_window_carries_the_app_id_its_desktop_entry_names() {
    let window = window_at(None, cell_of(Zoom::default(), 1.0));
    assert_eq!(window.name.as_deref(), Some(APP_ID));
    let entry = format!("{}/assets/{APP_ID}.desktop", env!("CARGO_MANIFEST_DIR"));
    let entry = std::fs::read_to_string(entry).expect("a desktop entry named by the app id");
    for line in [format!("StartupWMClass={APP_ID}"), format!("Icon={APP_ID}")] {
        assert!(entry.lines().any(|said| said == line), "{line}");
    }
}

/// A window whose desktop has said nothing draws `auto` dark.
#[test]
fn auto_is_drawn_dark_in_a_window() {
    let file = settings_file("theme");
    let app = windowed(session_keeping(&file, ThemeName::Auto));

    let dark = Palette::named(ThemeName::Dark, None).theme();
    assert_eq!(*app.world().resource::<Theme>(), dark);
}

/// A table whose rows are rebuilt keeps what it says beneath it, rather
/// than leaving it at the window's corner.
#[test]
fn what_a_table_says_stays_under_it_when_its_rows_are_rebuilt() {
    let mut app = windowed(fixture_session(None));
    crate::ui::test_harness::jobs_screen(&mut app);
    settle(&mut app);
    app.world_mut().resource_mut::<Jobs>().set_changed();
    settle(&mut app);

    let world = app.world_mut();
    let mut widgets = world.query_filtered::<(Entity, &SaidUnder), With<ComputedNode>>();
    let said: Vec<_> = widgets
        .iter(world)
        .map(|(widget, under)| (widget, under.0))
        .collect();
    assert!(!said.is_empty(), "the widgets are said");
    for (widget, container) in said {
        let parent = world.get::<ChildOf>(container).map(ChildOf::parent);
        assert_eq!(
            parent,
            Some(widget),
            "the container of {widget} is beneath it"
        );
    }
}

/// The picker's parts have no node of their own; they are said inside its
/// overlay, which stacks them over its backdrop, not at the window's root.
#[test]
fn the_file_pickers_parts_are_said_inside_its_overlay() {
    let mut app = windowed(fixture_session(None));
    run_command(&mut app, "book-open");
    settle(&mut app);

    let world = app.world_mut();
    let mut pickers = world.query::<&file_picker::Parts>();
    let mut parents = world.query::<&ChildOf>();
    let world: &World = world;
    let parts = pickers.single(world).expect("the picker is open");
    let parents = parents.query(world);
    for part in [parts.prompt, parts.field, parts.list, parts.placeholder] {
        let container = world.get::<SaidUnder>(part).expect("the part is said").0;
        let mut above = parents.iter_ancestors(container);
        let is_inside = above.any(|ancestor| world.get::<ModalOpen>(ancestor).is_some());
        assert!(is_inside, "{part} is said inside the overlay");
    }
    assert!(says(&mut app, &t!("open.file")), "the prompt");
}

/// The window's own stack without its window or its renderer: no cells
/// beneath, so what places, picks and draws is what the window runs.
fn windowed(session: Session) -> bevy_app::App {
    windowed_reading(None, session)
}

/// The same, reading `book`.
fn windowed_reading(book: Option<Book>, session: Session) -> bevy_app::App {
    let mut base = bevy_app::App::new();
    base.add_plugins((
        TaskPoolPlugin::default(),
        FrameCountPlugin,
        TimePlugin,
        TransformPlugin,
        InputPlugin,
        WindowPlugin {
            primary_window: Some(window_at(None, cell_of(Zoom::default(), 1.0))),
            close_when_requested: false,
            ..WindowPlugin::default()
        },
        AssetPlugin::default(),
    ));
    base.add_plugins((
        ImagePlugin::default(),
        TextureAtlasPlugin,
        MeshPlugin,
        CameraPlugin,
        TextPlugin,
        UiPlugin,
        UiWidgetsPlugins,
    ));
    headless_app_on(base, book, session, |app| {
        dressed(app);
        app.add_systems(Startup, spawn_camera);
        // The renderer's own camera system, which a harness with no render
        // device does not get from its plugin.
        app.init_resource::<ManualTextureViews>();
        app.add_systems(PostStartup, camera_system);
        app.add_systems(PostUpdate, camera_system);
    })
}

/// A pointer pressed and let go of at `at`, logical pixels in the window,
/// as winit would report it.
fn click_window_at(app: &mut bevy_app::App, at: Vec2) {
    let window = primary_window(app);
    let target = NormalizedRenderTarget::Window(
        WindowRef::Primary
            .normalize(Some(window))
            .expect("the primary window"),
    );
    let location = Location {
        target,
        position: at,
    };
    for action in [
        PointerAction::Move { delta: Vec2::ZERO },
        PointerAction::Press(PointerButton::Primary),
        PointerAction::Release(PointerButton::Primary),
    ] {
        app.world_mut().write_message(PointerInput::new(
            PointerId::Mouse,
            location.clone(),
            action,
        ));
        app.update();
    }
}

/// With nothing of the terminal beneath, a click at a hint's pixels in the
/// window runs its line.
#[test]
fn a_window_click_on_a_hint_runs_it() {
    let mut app = windowed(fixture_session(None));
    settle(&mut app);
    let world = app.world_mut();
    let cells = world
        .query_filtered::<(), With<ComputedNodeRect>>()
        .iter(world)
        .count();
    assert_eq!(cells, 0, "nothing of the terminal lays the tree out");

    let hint = target_of(&app, "help-open");
    let cell = app.world().resource::<CellSize>().vec();
    let middle = Vec2::new(f32::from(hint.x), f32::from(hint.y)) + Vec2::splat(0.5);
    click_window_at(&mut app, middle * cell);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Help);
}

/// A picture is laid out by the window's own cells, which are taller than the
/// half-blocks a terminal draws one in.
#[test]
fn a_picture_keeps_its_shape_in_the_window() {
    let book = book_showing(halved(320, 320));
    let mut app = windowed_reading(Some(book), fixture_session(None));
    decoded(&mut app);
    settle(&mut app);

    let world = app.world_mut();
    let cell = *world.resource::<CellSize>();
    let mut pages = world.query::<(&Slot, &Pictured)>();
    let area = (pages.iter(world))
        .find(|(slot, _)| **slot == Slot::Page)
        .map(|(_, pictured)| pictured.0[0].0)
        .expect("the page shows its picture");
    let (width, height) = (
        f32::from(area.width) * cell.x,
        f32::from(area.height) * cell.y,
    );
    assert!((width - height).abs() <= cell.y, "{width} by {height}");
}

/// A picture on the page is an image over the cells the page placed it
/// on, beneath what the page says, and nothing of its half-blocks is said;
/// laid out, it stands on its cells' pixels at any zoom.
#[test]
fn a_picture_is_an_image_over_its_cells() {
    let book = book_showing(halved(80, 48));
    let mut app = windowed_reading(Some(book), fixture_session(None));
    decoded(&mut app);

    let world = app.world_mut();
    let mut pages = world.query::<(&Slot, &Pictured, &SaidUnder)>();
    let (area, container) = (pages.iter(world))
        .find(|(slot, ..)| **slot == Slot::Page)
        .map(|(_, pictured, under)| (pictured.0[0].0, under.0))
        .expect("the page shows its picture");
    let mut images = world.query::<(&ImageNode, &Node, &ChildOf)>();
    let laid: Vec<_> = (images.iter(world))
        .map(|(_, node, parent)| (node.width, node.height, saying::said_into(world, parent)))
        .collect();
    assert_eq!(
        laid,
        [(
            Val::Em(f32::from(area.width)),
            Val::Rem(f32::from(area.height)),
            Some(container)
        )]
    );
    let cells = |value: Val| match value {
        Val::Em(cells) | Val::Rem(cells) => cells,
        _ => f32::NAN,
    };
    let (left, top) = (f32::from(area.x), f32::from(area.y));
    let (right, bottom) = (left + cells(laid[0].0), top + cells(laid[0].1));
    let mut rectangles =
        world.query_filtered::<(&BackgroundColor, &Node, &ChildOf), Without<ImageNode>>();
    let under_the_picture = (rectangles.iter(world))
        .filter(|(_, _, parent)| saying::said_into(world, parent) == Some(container))
        .filter(|(_, node, _)| {
            (left..right).contains(&cells(node.left)) && (top..bottom).contains(&cells(node.top))
        })
        .count();
    assert_eq!(under_the_picture, 0, "no half-block is stroked under it");

    app.update();
    the_picture_is_on_its_cells(&mut app, Zoom::default());

    let zoomed = Zoom::of(28).expect("a step");
    change_setting(&mut app, &Setting::Zoom(zoomed));
    app.update();
    the_picture_is_on_its_cells(&mut app, zoomed);
}

/// The picture's corner stands its cells' width and height from its
/// container's, in pixels.
fn the_picture_is_on_its_cells(app: &mut bevy_app::App, zoom: Zoom) {
    let world = app.world_mut();
    let mut pages = world.query::<(&Slot, &Pictured, &SaidUnder)>();
    let (area, container) = (pages.iter(world))
        .find(|(slot, ..)| **slot == Slot::Page)
        .map(|(_, pictured, under)| (pictured.0[0].0, under.0))
        .expect("the page shows its picture");
    let mut images = world.query_filtered::<Entity, With<ImageNode>>();
    let image = images.single(world).expect("one image");
    let mut laid = world.query::<(&ComputedNode, &UiGlobalTransform)>();
    let mut corner = |entity: Entity| {
        let (computed, transform) = laid.get(world, entity).expect("it is laid out");
        (transform.translation - computed.size / 2.0) * computed.inverse_scale_factor()
    };
    let wanted = Vec2::new(f32::from(area.x), f32::from(area.y)) * cell_of(zoom, 1.0);

    let found = corner(image) - corner(container);
    assert!(found.abs_diff_eq(wanted, 0.01), "{found} against {wanted}");
}

/// Whether any text the window says contains `wanted`.
fn says(app: &mut bevy_app::App, wanted: &str) -> bool {
    let world = app.world_mut();
    let mut texts = world.query::<AnyOf<(&Text, &TextSpan)>>();
    (texts.iter(world)).any(|(text, span)| {
        text.is_some_and(|text| text.contains(wanted))
            || span.is_some_and(|span| span.contains(wanted))
    })
}

/// The book's contents, an article's links and the English band each say
/// what they hold in the window.
#[test]
fn the_contents_the_links_and_the_band_are_said() {
    let book = fixture_book(&["今天天氣很好。", "明天會下雨。"]);
    let mut app = windowed_reading(Some(book), fixture_session(None));
    run_command(&mut app, "contents-toggle");
    settle(&mut app);
    assert!(says(&mut app, "第2章"), "the contents");

    run_command(&mut app, "translation-toggle");
    settle(&mut app);
    let world = app.world_mut();
    let mut slots = world.query::<(&Slot, &SaidUnder)>();
    let band = (slots.iter(world))
        .find(|(slot, _)| **slot == Slot::Translation)
        .map(|(_, under)| under.0)
        .expect("the band is said");
    let mut texts = world.query_filtered::<&ChildOf, With<Text>>();
    assert!(
        (texts.iter(world)).any(|parent| saying::said_into(world, parent) == Some(band)),
        "the band"
    );

    let article = Book {
        links: vec![Link {
            text: "氣象署說明".to_owned(),
            url: "https://news.example/cwa".to_owned(),
        }],
        ..as_book("颱風來襲".to_owned(), "颱風預計週三晚間登陸。".to_owned())
    };
    let mut app = windowed_reading(Some(article), fixture_session(None));
    run_command(&mut app, "links-open");
    settle(&mut app);
    assert!(says(&mut app, "氣象署說明"), "the links");
}

/// `key` pressed and let go of in the window, as winit reports it.
fn type_in_window(app: &mut bevy_app::App, key: Key, code: KeyCode) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        key_in_window(app, key.clone(), code, state);
    }
}

/// `key` going to `state` in the window, as winit reports it, and a tick.
fn key_in_window(app: &mut bevy_app::App, key: Key, code: KeyCode, state: ButtonState) {
    let window = primary_window(app);
    let text = match (&key, state) {
        (Key::Character(text), ButtonState::Pressed) => Some(text.clone()),
        _ => None,
    };
    app.world_mut().write_message(KeyboardInput {
        key_code: code,
        logical_key: key,
        state,
        text,
        repeat: false,
        window,
    });
    app.update();
}

/// A key typed in the window reaches the reader as it does in a terminal.
#[test]
fn a_key_typed_in_the_window_runs_its_line() {
    let mut app = windowed(fixture_session(None));
    settle(&mut app);

    type_in_window(&mut app, character('?'), KeyCode::Slash);
    settle(&mut app);

    assert_eq!(holder(&mut app), Holder::Help);
}

/// The primary window's entity.
fn primary_window(app: &mut bevy_app::App) -> Entity {
    (app.world_mut())
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .expect("a primary window")
}

/// What the input method commits, as winit reports it.
fn commit_in_window(app: &mut bevy_app::App, value: &str) {
    let window = primary_window(app);
    app.world_mut().write_message(Ime::Commit {
        window,
        value: value.to_owned(),
    });
    settle(app);
}

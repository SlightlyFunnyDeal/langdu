//! What the window spends: a widget said again only when its cells
//! change, pictures never scaled into cells, and one clipboard.

use bevy_ecs::message::Messages;
use bevy_ecs::system::RunSystemOnce;
use bevy_window::RequestRedraw;
use plurimus::terminal::LastCopied;

use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Entity, World};
use bevy_input::ButtonState;
use bevy_input::keyboard::{Key, KeyCode};

use super::{commit_in_window, key_in_window, windowed, windowed_reading};
use crate::ui::chrome::layout::Slot;
use crate::ui::desktop::pictures::Pictured;
use crate::ui::desktop::say::SaidUnder;
use crate::ui::reading::page::Paged;
use crate::ui::reading::pictures::Picturing;
use crate::ui::reading::pictures::tests::{
    book_showing, decoded, halved, hearing, not_yet_arrived,
};
use crate::ui::test_harness::{fixture_book, fixture_session, run_command, settle};

/// How many redraws `act` asks for.
pub(super) fn redraws_during(
    app: &mut bevy_app::App,
    act: impl FnOnce(&mut bevy_app::App),
) -> usize {
    app.world_mut()
        .resource_mut::<Messages<RequestRedraw>>()
        .clear();
    act(app);
    (app.world().resource::<Messages<RequestRedraw>>())
        .iter_current_update_messages()
        .count()
}

/// The paste box is rendered every frame, its text being behind a lock,
/// but a box nobody types into asks for no redraw; one typed into does.
#[test]
fn a_still_paste_box_lets_the_window_idle() {
    let mut app = windowed(fixture_session(None));
    run_command(&mut app, "paste-open");
    settle(&mut app);
    settle(&mut app);

    assert_eq!(redraws_during(&mut app, bevy_app::App::update), 0);
    commit_in_window(&mut app, "颱風");
    let typed = redraws_during(&mut app, |app| commit_in_window(app, "來襲"));
    assert!(typed > 0, "typing did not redraw");
}

/// A window draws each picture at its own pixels, so the page scales
/// none into cells.
#[test]
fn a_window_scales_no_picture_into_cells() {
    let book = book_showing(halved(80, 48));
    let mut app = windowed_reading(Some(book), fixture_session(None));
    decoded(&mut app);

    let drawn = app
        .world_mut()
        .run_system_once(|screen: Paged, mut picturing: Picturing| {
            screen
                .page()
                .map(|page| picturing.drawn(page, screen.drawn_at()).len())
        })
        .expect("the system runs");

    assert_eq!(drawn, Some(0));
}

/// How many images the page widget places over its cells.
fn placed(app: &mut bevy_app::App) -> usize {
    let world = app.world_mut();
    let mut pages = world.query::<(&Slot, &Pictured)>();
    (pages.iter(world))
        .find(|(slot, _)| **slot == Slot::Page)
        .map_or(0, |(_, pictured)| pictured.0.len())
}

/// A picture that arrives after its page is placed over its cells when it
/// comes, with nothing else changing on the page to place it.
#[test]
fn a_picture_arriving_is_placed_on_its_page() {
    let book = book_showing(halved(80, 48));
    let mut app = windowed_reading(Some(book), fixture_session(None));
    decoded(&mut app);
    let pixels = not_yet_arrived(&mut app, "plate.png");
    settle(&mut app);
    assert_eq!(placed(&mut app), 0, "placed before it arrived");

    let says = hearing(&mut app);
    says.send(("plate.png".to_owned(), pixels)).expect("heard");
    settle(&mut app);

    assert_eq!(placed(&mut app), 1);
}

/// plurimus keeps an echo of the last copy for a field's own paste, which
/// would paste it beside the system clipboard's; the window forgets it.
#[test]
fn the_window_keeps_no_copy_of_its_own() {
    let mut app = windowed(fixture_session(None));
    settle(&mut app);

    app.world_mut().resource_mut::<LastCopied>().0 = Some("颱風".to_owned());
    app.update();

    assert_eq!(app.world().resource::<LastCopied>().0, None);
}

/// The container `node` is said into, through the layer that holds it.
pub(super) fn said_into(world: &World, node: &ChildOf) -> Option<Entity> {
    world.get::<ChildOf>(node.parent()).map(ChildOf::parent)
}

fn said_under(app: &mut bevy_app::App, container: Entity) -> Vec<Entity> {
    let world = app.world_mut();
    (world.query::<(Entity, &ChildOf)>().iter(world))
        .filter(|(_, parent)| parent.parent() == container)
        .map(|(node, _)| node)
        .collect()
}

/// What the page said stays drawn through the frame that says it again,
/// since bevy lays out what replaces it only on the next one, so a move of
/// the highlight never leaves a frame with the page blank; on the next
/// frame only what replaced it is left.
#[test]
fn the_page_is_never_blank_while_its_highlight_moves() {
    let book = fixture_book(&["今天天氣很好。我們去公園散步。"]);
    let mut app = windowed_reading(Some(book), fixture_session(None));
    settle(&mut app);
    let world = app.world_mut();
    let container = (world.query::<(&Slot, &SaidUnder)>().iter(world))
        .find(|(slot, _)| **slot == Slot::Page)
        .map(|(_, under)| under.0)
        .expect("the page is said");
    let before = said_under(&mut app, container);
    assert_eq!(before.len(), 1, "all the page says is under one layer");

    key_in_window(
        &mut app,
        Key::ArrowRight,
        KeyCode::ArrowRight,
        ButtonState::Pressed,
    );
    let during = said_under(&mut app, container);
    assert!(during.len() > before.len(), "the page was not said again");
    assert!(
        before.iter().all(|node| during.contains(node)),
        "the page is blank for a frame"
    );

    app.update();
    let after = said_under(&mut app, container);
    assert!(
        after
            .iter()
            .all(|node| during.contains(node) && !before.contains(node))
    );
    assert_eq!(after.len(), during.len() - before.len());
}

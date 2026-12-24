//! What draws over what in the window, read from Bevy's own stacking.

use bevy_ecs::prelude::{Entity, With};
use bevy_ecs::world::World;
use bevy_ui::ComputedStackIndex;

use super::{SaidUnder, windowed_reading};
use crate::ui::chrome::overlay::Backdrop;
use crate::ui::reading::popup::Popup;
use crate::ui::test_harness::{fixture_book, fixture_session, run_command, settle};

/// In the window as in the terminal, an overlay opened while the card is
/// up covers it, and news covers both: Bevy stacks the card's container,
/// a root at the popover's height, under the overlay's root.
#[test]
fn an_overlay_covers_the_card_and_news_both_in_the_window() {
    let book = fixture_book(&["今天天氣很好。"]);
    let mut app = windowed_reading(Some(book), fixture_session(None));
    run_command(&mut app, "dictionary-toggle");
    settle(&mut app);
    settle(&mut app);
    crate::ui::test_harness::jobs_screen(&mut app);
    settle(&mut app);

    let world = app.world_mut();
    let container = (world
        .query_filtered::<&SaidUnder, With<Popup>>()
        .single(world))
    .expect("the card is said")
    .0;
    let stacked = |world: &World, entity: Entity| {
        world.get::<ComputedStackIndex>(entity).map(|index| index.0)
    };
    let card = stacked(world, container);
    let overlay = (world
        .query_filtered::<Entity, With<Backdrop>>()
        .single(world))
    .ok()
    .and_then(|root| stacked(world, root));
    let news = (world
        .query_filtered::<Entity, With<plurimus::widgets::ToastStack>>()
        .single(world))
    .ok()
    .and_then(|stack| stacked(world, stack));

    assert!(card.is_some() && overlay.is_some() && news.is_some());
    assert!(
        card < overlay,
        "the card {card:?} over the overlay {overlay:?}"
    );
    assert!(
        overlay < news,
        "the overlay {overlay:?} over the news {news:?}"
    );
}

/// A toast's frame is a cell wide in the window too, where a cell is many
/// pixels.
#[test]
fn a_toast_is_framed_in_cells_in_the_window() {
    let book = fixture_book(&["今天天氣很好。"]);
    let mut app = windowed_reading(Some(book), fixture_session(None));
    settle(&mut app);
    (app.world_mut()
        .resource_mut::<crate::ui::chrome::toast::Toasts>())
    .say("framed");
    settle(&mut app);
    settle(&mut app);

    let cell = app.world().resource::<plurimus::terminal::CellSize>().vec();
    let world = app.world_mut();
    let toast = (world
        .query_filtered::<&bevy_ui::ComputedNode, With<plurimus::widgets::Toast>>()
        .single(world))
    .expect("one toast");
    let border = toast.border().min_inset * toast.inverse_scale_factor();
    assert_eq!(border, cell, "the frame is not a cell");
}

//! Where the sidebar sits, and what it leaves the page.
//!
//! The page and the list are two nodes of one row, so they cannot
//! disagree about where the edge between them is.

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Added, Component, Query, Res, With, Without};
use bevy_ui::{FlexDirection, JustifyContent, Node, UiRect, Val};

use crate::ui::chrome::layout::{Slot, cols, growing};
use crate::ui::reading::layout::Orientation;
use crate::ui::reading::page::Flow;

/// The border the sidebar's box draws on each side.
const BORDER: f32 = 1.0;

/// The row the page and the sidebar share: the page first, the list
/// after it.
#[derive(Component, Debug)]
pub struct Band;

/// The sidebar's node, `width` cells wide with its border, which keeps
/// its width and leaves the page the rest.
pub(super) fn sidebar(width: u16) -> Node {
    Node {
        border: UiRect::axes(Val::Em(BORDER), Val::Rem(BORDER)),
        flex_shrink: 0.0,
        ..cols(f32::from(width))
    }
}

/// Which way the row runs.
///
/// The list docks on the side the text reads away from - right where lines
/// run left to right, left where columns run right to left - so it never
/// stands where the next word is.
const fn docked_for(orientation: Orientation) -> FlexDirection {
    match orientation {
        Orientation::Horizontal => FlexDirection::Row,
        Orientation::Vertical => FlexDirection::RowReverse,
    }
}

/// The cells kept clear either side of the page.
const MARGIN: f32 = 2.0;

/// The longest line the page sets, in full-width characters: a wide
/// terminal shows more lines rather than longer ones.
const MEASURE: f32 = 36.0;

/// What a full-width character takes across a row.
const FULL_WIDTH: f32 = 2.0;

/// The page's column, which keeps the margin either side of the page and
/// centres it in what is left.
pub fn page_column() -> Node {
    Node {
        justify_content: JustifyContent::Center,
        padding: UiRect::horizontal(Val::Em(MARGIN)),
        ..growing()
    }
}

/// The measure along the way lines run: across a row for horizontal text,
/// down a column for vertical.
fn measured(page: &mut Node, orientation: Orientation) {
    let (width, height) = match orientation {
        Orientation::Horizontal => (Val::Em(MEASURE * FULL_WIDTH), Val::Auto),
        Orientation::Vertical => (Val::Auto, Val::Rem(MEASURE)),
    };
    if page.max_width != width || page.max_height != height {
        page.max_width = width;
        page.max_height = height;
    }
}

/// Keeps the list on the side the text reads away from, and the page to
/// its measure along the way its lines run.
pub fn dock_contents(
    flow: Res<Flow>,
    spawned: Query<(), Added<Band>>,
    mut bands: Query<&mut Node, With<Band>>,
    mut pages: Query<(&Slot, &mut Node), Without<Band>>,
) {
    if !flow.is_changed() && spawned.is_empty() {
        return;
    }
    let direction = docked_for(flow.orientation());
    for mut band in &mut bands {
        if band.flex_direction != direction {
            band.flex_direction = direction;
        }
    }
    for (slot, mut page) in &mut pages {
        if *slot == Slot::Page {
            measured(&mut page, flow.orientation());
        }
    }
}

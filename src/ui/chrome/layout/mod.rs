//! The frame the page and its boxes are laid out in: one `bevy_ui` tree the terminal
//! fills, with each cell widget drawn where its node is laid out.
//!
//! Every size is in cells: `Val::Rem` is a row and `Val::Em` a column, one
//! pixel each at plurimus's default cell size.

use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Bundle, Commands, Component, Entity, Mut, Query, Ref};
use bevy_ui::picking_backend::UiPickingCamera;
use bevy_ui::{Display, FlexDirection, Node, UiRect, Val};
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::TerminalCamera;
use plurimus::widget::{UiArea, UiWidget};

use plurimus::ui::{Hovered, PressFocusDisabled};

mod cells;

pub use cells::default_viewport;
pub use cells::{BodyRect, measure_body, place_widgets};

use crate::ui::chrome::frame::spawn_head;
use crate::ui::chrome::hints::bar::press_hint;
use crate::ui::chrome::toast::spawn_toast_stack;

/// Rows the hints take along the bottom.
pub const HINT_ROWS: u16 = 1;

/// What marks the row a list's cursor is on.
pub const CURSOR: &str = "› ";

/// The cell the frame's border takes on each side.
const FRAME_BORDER: f32 = 1.0;

/// Which widget an entity is, for the systems that draw into it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// The border the page is drawn inside, its head naming the book.
    Frame,
    /// The page of text.
    Page,
    /// The English of the sentence in hand, in a band under the page.
    Translation,
    /// The keys along the bottom.
    Hints,
}

/// What the frame and the hints leave: the node the page and the
/// overlays are laid out in.
#[derive(Component, Debug)]
pub struct Body;

/// Puts `widget` in the slot that draws it.
pub fn draw_in(slots: &mut Query<(&Slot, &mut UiWidget)>, slot: Slot, widget: UiWidget) {
    if let Some((_, mut drawn)) = slots.iter_mut().find(|(drawn, _)| **drawn == slot) {
        *drawn = widget;
    }
}

/// Where the widget in `slot` is drawn, as its node was last laid out,
/// and whether that moved this frame.
pub fn placement<'a>(
    areas: &'a Query<(&Slot, Ref<UiArea>)>,
    slot: Slot,
) -> Option<Ref<'a, UiArea>> {
    areas
        .iter()
        .find(|(placed, _)| **placed == slot)
        .map(|(_, area)| area)
}

/// The rect a placed widget is drawn in.
pub const fn fixed(area: UiArea) -> Rect {
    match area {
        UiArea::Fixed(rect) => rect,
        UiArea::Fill => Rect::ZERO,
    }
}

/// A widget drawn where its node is laid out, which `place_widgets` keeps
/// it to.
#[must_use]
pub const fn placed() -> UiArea {
    UiArea::Fixed(Rect::ZERO)
}

/// A node as big as its parent.
#[must_use]
pub fn filling() -> Node {
    Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        min_width: Val::ZERO,
        min_height: Val::ZERO,
        ..Node::default()
    }
}

/// A node that takes what its fixed neighbours leave, shrinking below its
/// own contents rather than pushing them off the screen.
#[must_use]
pub fn growing() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: Val::ZERO,
        ..filling()
    }
}

/// A node of `rows` across its parent, which a growing neighbour does not
/// shrink; only a parent too short for it does.
#[must_use]
pub fn rows(rows: f32) -> Node {
    Node {
        height: Val::Rem(rows),
        ..filling()
    }
}

/// A node of `cols` down its parent, which a growing neighbour does not
/// shrink; only a parent too narrow for it does.
#[must_use]
pub fn cols(cols: f32) -> Node {
    Node {
        width: Val::Em(cols),
        ..filling()
    }
}

/// The widget in `slot`, drawn where its node is laid out.
#[must_use]
pub fn drawn(slot: Slot) -> impl Bundle {
    (slot, UiWidget::default(), placed())
}

/// Lays `node` out while `is_shown`, and takes it out of the layout
/// otherwise, touching it only where that changes something.
pub fn set_display(node: &mut Mut<Node>, is_shown: bool) {
    let display = if is_shown {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
}

/// Makes `node` so many `cells` wide, where that changes it, since what
/// is round it is laid out again for it.
pub fn set_width(node: &mut Mut<Node>, cells: u16) {
    let width = Val::Em(f32::from(cells));
    if node.width != width {
        node.width = width;
    }
}

/// The camera, the root, the frame and the hints, and the body the page
/// hangs under inside the frame, which is what this answers with.
pub fn spawn_frame(commands: &mut Commands) -> Entity {
    // Marked so a node marked `Pickable`, as a toast is, takes a click;
    // a node that only lays others out still takes none.
    commands.spawn((TerminalCamera::default(), UiPickingCamera));
    let root = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..filling()
        })
        .id();
    let frame = commands
        .spawn((
            Slot::Frame,
            UiWidget::default(),
            placed(),
            framed(),
            ChildOf(root),
        ))
        .id();
    let body = commands.spawn((Body, filling(), ChildOf(frame))).id();
    commands
        .spawn((
            drawn(Slot::Hints),
            Hovered::default(),
            PressFocusDisabled,
            Node {
                flex_shrink: 0.0,
                ..rows(f32::from(HINT_ROWS))
            },
            ChildOf(root),
        ))
        .observe(press_hint);
    spawn_head(commands, root);
    spawn_toast_stack(commands, body);
    body
}

/// The frame's node: what is left above the hints, less its border.
fn framed() -> Node {
    Node {
        border: UiRect::axes(Val::Em(FRAME_BORDER), Val::Rem(FRAME_BORDER)),
        ..growing()
    }
}

#[cfg(test)]
mod tests;

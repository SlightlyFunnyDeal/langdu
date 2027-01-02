//! Where an overlay's box stands in the body: centred, or drawn up from
//! its foot, and kept there as the terminal is resized.

use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::prelude::{Component, Query, Res};
use bevy_ui::{Node, PositionType, Val};

use crate::ui::chrome::layout::BodyRect;

/// How much of the body a box sized by share takes each way, in eighths:
/// one rule for all of them, so a box laid over the page reads as the same
/// kind of thing whichever one it is, with the page's edges still showing.
const SHARE_EIGHTHS: u32 = 6;

/// The least such a box takes, across and down, where the body has it: its
/// share of an 80 by 24 terminal's, laid out for a finger. In a smaller one
/// the page behind gives way to what is read in the box.
const SHARE_LEAST: (u16, u16) = (58, 14);

/// A box centred over the body, by its outer size.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Centred {
    /// So many cells across and down, cut to the body where it is smaller.
    Cells {
        /// Its width.
        cols: u16,
        /// Its height.
        rows: u16,
    },
    /// The body's share each way, or [`SHARE_LEAST`] where that is more.
    Share,
}

impl Centred {
    /// The box's cells in a body of `room`, never more than it.
    fn size_in(self, (cols, rows): (u16, u16)) -> (u16, u16) {
        let share = |room: u16| (u32::from(room) * SHARE_EIGHTHS / 8) as u16;
        match self {
            Self::Cells {
                cols: wide,
                rows: tall,
            } => (wide.min(cols), tall.min(rows)),
            Self::Share => (
                share(cols).max(SHARE_LEAST.0).min(cols),
                share(rows).max(SHARE_LEAST.1).min(rows),
            ),
        }
    }
}

/// A box of `cols` by `rows` cells centred over the body.
#[must_use]
pub fn centred(cols: u16, rows: u16) -> (Node, Centred) {
    (standing(), Centred::Cells { cols, rows })
}

/// A box centred over the body, taking its share of it each way.
#[must_use]
pub fn shared() -> (Node, Centred) {
    (standing(), Centred::Share)
}

/// A box across the foot of the body, `rows` tall where the body has
/// them; the layout keeps it there through a resize.
#[must_use]
pub fn footed(rows: u16) -> Node {
    Node {
        left: Val::ZERO,
        right: Val::ZERO,
        bottom: Val::ZERO,
        height: Val::Rem(f32::from(rows)),
        max_height: Val::Percent(100.0),
        ..standing()
    }
}

/// A node laid out over its siblings rather than among them.
fn standing() -> Node {
    Node {
        position_type: PositionType::Absolute,
        ..Node::default()
    }
}

/// Sizes and places each centred box on whole cells - the one writer of
/// its size and place - again whenever the body changes size. Left to the
/// layout, a box an odd number of cells narrower than the body starts on
/// half a cell.
pub(super) fn centre_boxes(body: Res<BodyRect>, mut boxes: Query<(Ref<Centred>, &mut Node)>) {
    let room = (body.0.width, body.0.height);
    for (centred, mut node) in &mut boxes {
        if !body.is_changed() && !centred.is_changed() {
            continue;
        }
        let (cols, rows) = centred.size_in(room);
        let placed = (
            Val::Em(f32::from(cols)),
            Val::Rem(f32::from(rows)),
            Val::Em(f32::from((room.0 - cols) / 2)),
            Val::Rem(f32::from((room.1 - rows) / 2)),
        );
        if (node.width, node.height, node.left, node.top) != placed {
            (node.width, node.height, node.left, node.top) = placed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Centred;

    /// A box over the page takes its share of a large body, its least of a
    /// smaller one, and all of one smaller still.
    #[test]
    fn a_shared_box_fills_a_body_smaller_than_its_least() {
        for (body, size) in [
            ((118, 37), (88, 27)),
            ((78, 21), (58, 15)),
            ((78, 19), (58, 14)),
            ((70, 16), (58, 14)),
            ((58, 14), (58, 14)),
            ((38, 9), (38, 9)),
        ] {
            assert_eq!(Centred::Share.size_in(body), size, "{body:?}");
        }
    }
}

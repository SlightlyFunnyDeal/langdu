//! What of the bottom row gives way where it is narrow: the hints, least
//! useful first, and before the last of them the keys at the right.

use super::{EDGE, HINT_GAP, Hint, Press};
use crate::common::command::other;
use crate::ui::text::display_width;

/// Which of the keys at the right go, in this order, where the row has no
/// room for the first hint beside them.
const GIVING_WAY: [&str; 2] = [other::SETTINGS_OPEN.name, other::PALETTE_OPEN.name];

/// Takes from `globals` what gives way, one at a time, until what is left
/// `fits`; `press` is what a click on one does.
pub(super) fn give_way<T>(
    globals: &mut Vec<T>,
    press: impl Fn(&T) -> Option<Press>,
    fits: impl Fn(&[T]) -> bool,
) {
    for line in GIVING_WAY {
        if fits(globals) {
            return;
        }
        globals.retain(|global| press(global) != Some(Press::Line(line)));
    }
}

/// What the row says, cut to `width`: as many hints as fit, most useful
/// first, beside the keys at the right.
#[derive(Debug, PartialEq, Eq)]
pub struct Fitted {
    /// The hints that fit, in order.
    pub hints: Vec<Hint>,
    /// The keys at the right: fewer where the first hint does not fit beside
    /// them all, and none where they alone do not fit.
    pub globals: Vec<Hint>,
}

/// Fits the row into `width` cells.
#[must_use]
pub fn fitted((mut hints, mut globals): (Vec<Hint>, Vec<Hint>), width: u16) -> Fitted {
    let room = width.saturating_sub(display_width(EDGE) * 2);
    let first = hints
        .first()
        .map_or(0, |hint| hint.width() + display_width(HINT_GAP));
    give_way(
        &mut globals,
        |hint| hint.keys.first().map(|(_, press)| *press),
        |globals| run_width(globals) + first <= room,
    );
    if run_width(&globals) > room {
        globals.clear();
    }
    let taken = match globals.as_slice() {
        [] => 0,
        globals => run_width(globals) + display_width(HINT_GAP),
    };
    let left = room.saturating_sub(taken);
    while !hints.is_empty() && run_width(&hints) > left {
        hints.pop();
    }
    Fitted { hints, globals }
}

/// What a run of hints takes, with the gaps between them.
pub(super) fn run_width(hints: &[Hint]) -> u16 {
    let gaps = u16::try_from(hints.len().saturating_sub(1)).unwrap_or(u16::MAX);
    hints.iter().map(Hint::width).sum::<u16>() + gaps * display_width(HINT_GAP)
}

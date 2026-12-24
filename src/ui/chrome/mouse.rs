//! What the pointer does beyond what the widgets do of themselves: a
//! double click told from a single one, a notch of the wheel read, and a
//! click on a drawn list found its row.

use bevy_app::{App, First};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Commands, Entity, Local, On, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::pointer::PointerButton;
use plurimus::terminal::CellSize;
use plurimus::ui::ComputedWidgetArea;
use plurimus::ui::pointer::click_cell;
use plurimus::ui::scroll::ScrollBy;
use plurimus::widgets::ActiveDescendant;

use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::overlay::{ListTop, Pick, Skipped};
use crate::ui::settings::Preferences;

/// What the click of this frame was, for a list whose click and Enter
/// both arrive as one selection: a single click moves its cursor, and only
/// a second on the same row runs it.
///
/// Of the frame alone, so a click that selected nothing is not taken for
/// the Enter that follows it.
#[derive(Resource, Debug, Default)]
pub struct Clicked {
    is_acting: Option<bool>,
    last: Option<(Entity, Option<Entity>)>,
}

impl Clicked {
    /// Whether this frame's selection came from a click that only moves
    /// the cursor: a single click, and never a finger's tap.
    #[must_use]
    pub const fn is_single(&self) -> bool {
        matches!(self.is_acting, Some(false))
    }
}

/// Notes every primary click with the cursor of what it landed on, which
/// its press has already moved to the row under it: a double click is a
/// second click on the row the first one left the cursor on. For a finger
/// every tap counts as the second, so a list acts on the first.
fn note_click(
    click: On<PointerClick>,
    (cursors, preferences): (Query<&ActiveDescendant>, Res<Preferences>),
    mut clicked: ResMut<Clicked>,
) {
    if click.entity != click.original_event_target() || click.button != PointerButton::Primary {
        return;
    }
    let on = (
        click.entity,
        cursors.get(click.entity).ok().and_then(|cursor| cursor.0),
    );
    let is_touch = preferences.settings().touch;
    clicked.is_acting = Some(is_touch || is_double(&click, clicked.last == Some(on)));
    clicked.last = Some(on);
}

fn forget_click(mut clicked: ResMut<Clicked>) {
    if clicked.is_acting.is_some() {
        clicked.is_acting = None;
    }
}

/// Whether `click` is the second of a double click, given whether it
/// landed on what the first one did: the rule the page, the palette and
/// the lists go by under a mouse, each saying what landing on the same
/// thing means there. A finger's tap is not timed against another.
#[must_use]
pub const fn is_double(click: &PointerClick, is_on_the_same: bool) -> bool {
    click.count >= 2 && is_on_the_same
}

/// Which way a notch of the wheel turns, onward being down; nothing for
/// one across.
#[must_use]
pub const fn notch(scrolled: &ScrollBy) -> Option<bool> {
    match scrolled.step.1 {
        0 => None,
        rows => Some(rows > 0),
    }
}

/// The row of a drawn list a primary click landed on, the list's first
/// drawn row being `top`.
#[must_use]
pub fn clicked_row(
    click: &PointerClick,
    area: ComputedWidgetArea,
    top: ListTop,
    cell: CellSize,
) -> Option<usize> {
    if click.button != PointerButton::Primary {
        return None;
    }
    let at = click_cell(click, &area, cell)?;
    Some(top.0 + usize::from(at.y - area.0.y))
}

/// The rows a finger's tap goes to in a drawn list; one on any other row picks
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taps {
    /// Whichever row it lands on.
    Any,
    /// The row already in hand, in a list whose rows are picked for more than
    /// going to them.
    InHand,
}

/// The clicks on a drawn list: the first on a row picks it, and a second goes
/// where it says, in a list whose rows go anywhere.
#[derive(SystemParam)]
pub struct RowClicks<'w, 's> {
    lists: Query<
        'w,
        's,
        (
            &'static ComputedWidgetArea,
            &'static ListTop,
            &'static mut Pick,
            Option<&'static Skipped>,
        ),
    >,
    cell: Res<'w, CellSize>,
    preferences: Res<'w, Preferences>,
    last: Local<'s, Option<usize>>,
}

impl RowClicks<'_, '_> {
    /// Picks the row `click` landed on, unless the list skips it, and answers
    /// with it if it is to be gone to: on a second click there or, with touch
    /// on, a tap `taps` allows. One observer does both, since two on a list run
    /// in no order to rely on.
    pub fn pick_or_go(&mut self, click: &PointerClick, taps: Taps) -> Option<usize> {
        let (area, top, mut pick, skipped) = self.lists.get_mut(click.entity).ok()?;
        let row = clicked_row(click, *area, *top, *self.cell);
        let is_again = std::mem::replace(&mut *self.last, row) == row;
        let row = row.filter(|row| !Skipped::skips(skipped, *row))?;
        let was_in_hand = pick.at() == row;
        let picked = pick.picking(row);
        pick.set_if_neq(picked);
        let is_touch = self.preferences.settings().touch;
        let goes = match taps {
            // The second of two quick taps would land on what the first
            // brought up under it.
            Taps::Any if is_touch => click.count < 2,
            Taps::InHand if is_touch => was_in_hand,
            _ => is_double(click, is_again),
        };
        if goes {
            *self.last = None;
        }
        (goes && picked.at() == row).then_some(row)
    }
}

/// Picks the row of a list clicked, for a list whose rows run nothing.
pub fn pick_clicked(click: On<PointerClick>, mut clicks: RowClicks) {
    clicks.pick_or_go(&click, Taps::InHand);
}

/// Picks the row clicked, for a list whose Enter runs `command` on the row in
/// hand: going to a row runs it too.
pub fn run_clicked(
    command: &'static str,
    taps: Taps,
) -> impl Fn(On<PointerClick>, RowClicks, Res<Registry>, Commands) {
    move |click: On<PointerClick>,
          mut clicks: RowClicks,
          registry: Res<Registry>,
          mut commands: Commands| {
        if clicks.pick_or_go(&click, taps).is_some() {
            registry.run_line(&mut commands, command);
        }
    }
}

/// Tells a double click from a single one, for the lists that need to.
pub fn add_mouse(app: &mut App) {
    app.init_resource::<Clicked>();
    app.add_observer(note_click);
    app.add_systems(First, forget_click);
}

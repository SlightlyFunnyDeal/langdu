//! A list drawn in an overlay: the rows in view, the one picked, and what
//! a click and the wheel do to the pick.
//!
//! Every overlay that lists rows it draws itself lists them this way, so
//! what they share is here and what a row says is theirs.

use std::ops::Range;

use crate::common::command::{Args, Outcome};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Bundle, Commands, Component, Entity, On, Query};
use bevy_ecs::system::{EntityCommands, In, SystemParam};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::Style;
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_core::widgets::Widget;
use plurimus::text::text_field;
use plurimus::ui::scroll::{ScrollBy, WheelReceptive};
use plurimus::widget::{TerminalWidget, UiArea, UiWidget};

use super::{Roots, blank, topmost};
use crate::ui::chrome::keys::TakesKeys;
use crate::ui::chrome::layout::{fixed, growing, placed, rows};
use crate::ui::chrome::mouse::notch;
use crate::ui::text::{clipped_end, display_width, padded};

/// The cells between a row's columns.
pub const GAP: &str = "  ";

/// The row a line is typed on, above the list it narrows.
const LINE_ROWS: u16 = 1;

/// The first of a list's rows drawn, kept on the list's widget from one
/// drawing to the next so the rows stay where a pointer found them.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ListTop(pub usize);

impl ListTop {
    /// The top that shows `picked` among `height` rows, moved from this
    /// one only as far as that takes.
    #[must_use]
    pub const fn showing(self, picked: usize, height: usize) -> Self {
        let lowest = picked.saturating_sub(height.saturating_sub(1));
        if self.0 > picked {
            Self(picked)
        } else if self.0 < lowest {
            Self(lowest)
        } else {
            self
        }
    }

    /// The rows of `len` that `height` rows from here show.
    #[must_use]
    pub fn in_view(self, height: usize, len: usize) -> Range<usize> {
        self.0.min(len)..len.min(self.0.saturating_add(height))
    }
}

/// Which of a list's rows is picked, of how many there are.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    at: usize,
    len: usize,
}

impl Pick {
    /// The first of `len` rows picked.
    #[must_use]
    pub const fn first_of(len: usize) -> Self {
        Self { at: 0, len }
    }

    /// Where the pick is.
    #[must_use]
    pub const fn at(self) -> usize {
        self.at
    }

    /// The pick a row on, or back, stopping at either end rather than
    /// wrapping: a list that wraps loses the reader their place.
    #[must_use]
    pub const fn stepped(self, onward: bool) -> Self {
        let at = if onward {
            self.at.saturating_add(1)
        } else {
            self.at.saturating_sub(1)
        };
        Self { at, ..self }.over(self.len)
    }

    /// The pick on `at`, if a row is there.
    #[must_use]
    pub const fn picking(self, at: usize) -> Self {
        if at < self.len {
            Self { at, ..self }
        } else {
            self
        }
    }

    /// The pick a row on, or back, past every row `skipped` names, or this
    /// one where none is left that way.
    #[must_use]
    pub fn stepped_past(self, onward: bool, skipped: Option<&Skipped>) -> Self {
        let mut stepped = self;
        loop {
            let next = stepped.stepped(onward);
            if next == stepped {
                return self;
            }
            if !Skipped::skips(skipped, next.at) {
                return next;
            }
            stepped = next;
        }
    }

    /// The pick `rows` rows on, or back, held at either end, on the
    /// nearest row there that `skipped` does not name.
    #[must_use]
    pub fn paged(self, onward: bool, rows: usize, skipped: Option<&Skipped>) -> Self {
        let at = if onward {
            self.at.saturating_add(rows)
        } else {
            self.at.saturating_sub(rows)
        };
        let landed = Self { at, ..self }.over(self.len);
        if !Skipped::skips(skipped, landed.at) {
            return landed;
        }
        let past = landed.stepped_past(onward, skipped);
        if past == landed {
            landed.stepped_past(!onward, skipped)
        } else {
            past
        }
    }

    /// The first of `len` rows that `skipped` does not name.
    #[must_use]
    pub fn first_past(len: usize, skipped: &Skipped) -> Self {
        let first = Self::first_of(len);
        match skipped.0.first() {
            Some(true) => first.stepped_past(true, Some(skipped)),
            _ => first,
        }
    }

    /// The same pick over `len` rows, kept within them.
    #[must_use]
    pub const fn over(self, len: usize) -> Self {
        let last = len.saturating_sub(1);
        Self {
            at: if self.at < last { self.at } else { last },
            len,
        }
    }
}

/// Which of a list's rows a pick passes over, by row: a heading, or a row
/// that cannot be taken.
#[derive(Component, Debug, Default, Clone, PartialEq, Eq)]
pub struct Skipped(pub Vec<bool>);

impl Skipped {
    /// Whether the row `at` is passed over, in a list that may skip none.
    pub fn skips(skipped: Option<&Self>, at: usize) -> bool {
        skipped.is_some_and(|skipped| skipped.0.get(at).copied().unwrap_or(false))
    }
}

/// A list's rows as drawn: those in view, built where what they show
/// changes rather than each frame, or what is said when there are none.
#[derive(Debug)]
pub struct ListRows {
    lines: Vec<Line<'static>>,
    empty: Line<'static>,
}

impl ListRows {
    /// The widget drawing `lines`, top first, or `empty` in their place.
    pub fn widget(lines: Vec<Line<'static>>, empty: Line<'static>) -> UiWidget {
        UiWidget::new(Self { lines, empty })
    }
}

impl TerminalWidget for ListRows {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        blank(area, buffer);
        if self.lines.is_empty() {
            Widget::render(&self.empty, area, buffer);
            return;
        }
        for (row, line) in (area.y..area.bottom()).zip(&self.lines) {
            Widget::render(line, Rect::new(area.x, row, area.width, 1), buffer);
        }
    }
}

/// Spawns a field, carrying `field`, over a list, carrying `list`, in an
/// overlay's box `inside`. The field takes the keyboard.
///
/// The field, then the list, for the caller to observe.
pub fn spawn_input_list(
    commands: &mut Commands,
    inside: Entity,
    (field, list): (impl Bundle, impl Bundle),
) -> (Entity, Entity) {
    let field = commands
        .spawn((
            field,
            TakesKeys,
            text_field(""),
            placed(),
            rows(f32::from(LINE_ROWS)),
            ChildOf(inside),
        ))
        .id();
    let list = spawn_pick_list(commands, inside, list).id();
    (field, list)
}

/// Spawns a list, carrying `list`, in an overlay's box `inside`, its pick
/// moved by the wheel. What a click does is the caller's to observe.
pub fn spawn_pick_list<'a>(
    commands: &'a mut Commands,
    inside: Entity,
    list: impl Bundle,
) -> EntityCommands<'a> {
    let mut spawned = commands.spawn((
        list,
        UiWidget::default(),
        placed(),
        growing(),
        ListTop::default(),
        WheelReceptive,
        ChildOf(inside),
    ));
    spawned.observe(pick_on_wheel);
    spawned
}

/// The rows of a list that `height` rows show, each built by `row` from its
/// place in the list and the one `pick` is on drawn in `picked`; `top` moves
/// as far as showing that one takes.
pub fn rows_in_view(
    top: &mut ListTop,
    pick: Pick,
    height: u16,
    picked: Style,
    row: impl Fn(usize) -> Line<'static>,
) -> Vec<Line<'static>> {
    let height = usize::from(height);
    *top = top.showing(pick.at, height);
    top.in_view(height, pick.len)
        .map(|at| {
            let line = row(at);
            if at == pick.at {
                line.patch_style(picked)
            } else {
                line
            }
        })
        .collect()
}

/// What moving the pick of the topmost overlay's list reaches: the open
/// overlays, the lists in them, and which overlay each list is in.
#[derive(SystemParam)]
pub struct Listing<'w, 's> {
    roots: Roots<'w, 's>,
    lists: Query<
        'w,
        's,
        (
            Entity,
            &'static mut Pick,
            Option<&'static Skipped>,
            Option<&'static UiArea>,
        ),
    >,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl Listing<'_, '_> {
    /// Moves the pick a row on, or back, in the list of the topmost
    /// overlay, which is the one holding the keyboard.
    fn step(&mut self, onward: bool) -> Outcome {
        self.move_pick(|pick, skipped, _| pick.stepped_past(onward, skipped))
    }

    /// Moves the pick a list's height on, or back.
    fn page(&mut self, onward: bool) -> Outcome {
        self.move_pick(|pick, skipped, height| pick.paged(onward, height, skipped))
    }

    /// Moves the pick to the first row, or the last.
    fn edge(&mut self, onward: bool) -> Outcome {
        self.move_pick(|pick, skipped, _| pick.paged(onward, usize::MAX, skipped))
    }

    /// Moves the pick of the topmost overlay's list as `moved` says, given
    /// what it skips and how many rows it shows.
    fn move_pick(&mut self, moved: impl Fn(Pick, Option<&Skipped>, usize) -> Pick) -> Outcome {
        let Some(top) = topmost(&self.roots) else {
            return Outcome::Done;
        };
        for (list, mut pick, skipped, area) in &mut self.lists {
            if self.parents.iter_ancestors(list).any(|above| above == top) {
                let height = area.map_or(1, |area| usize::from(fixed(*area).height).max(1));
                let to = moved(*pick, skipped, height);
                pick.set_if_neq(to);
            }
        }
        Outcome::Done
    }
}

/// Picks the next row of the topmost overlay's list.
pub fn next_in_list(_: In<Args>, mut listing: Listing) -> Outcome {
    listing.step(true)
}

/// Picks the row before.
pub fn previous_in_list(_: In<Args>, mut listing: Listing) -> Outcome {
    listing.step(false)
}

/// Picks the row a page down the topmost overlay's list.
pub fn page_down_in_list(_: In<Args>, mut listing: Listing) -> Outcome {
    listing.page(true)
}

/// Picks the row a page up.
pub fn page_up_in_list(_: In<Args>, mut listing: Listing) -> Outcome {
    listing.page(false)
}

/// Picks the first row.
pub fn first_in_list(_: In<Args>, mut listing: Listing) -> Outcome {
    listing.edge(false)
}

/// Picks the last row.
pub fn last_in_list(_: In<Args>, mut listing: Listing) -> Outcome {
    listing.edge(true)
}

/// Moves a list's pick a row a notch.
fn pick_on_wheel(scrolled: On<ScrollBy>, mut picks: Query<(&mut Pick, Option<&Skipped>)>) {
    if let Some(onward) = notch(&scrolled)
        && let Ok((mut pick, skipped)) = picks.get_mut(scrolled.entity)
    {
        let stepped = pick.stepped_past(onward, skipped);
        pick.set_if_neq(stepped);
    }
}

/// A row of `mark`, `text` cut to the room `right` leaves, and `right`.
pub fn columns(mark: &str, text: &str, right: &str, width: u16) -> String {
    let room = width
        .saturating_sub(display_width(mark))
        .saturating_sub(display_width(GAP))
        .saturating_sub(display_width(right));
    let text = padded(&clipped_end(text, room), room);
    clipped_end(&format!("{mark}{text}{GAP}{right}"), width)
}

#[cfg(test)]
mod tests {
    use plurimus::ratatui_core::style::{Modifier, Style};
    use plurimus::ratatui_core::text::Line;

    use super::{ListTop, Pick, Skipped, rows_in_view};

    #[test]
    fn a_pick_stops_at_either_end() {
        let pick = Pick::first_of(3);

        assert_eq!(pick.stepped(false).at(), 0);
        assert_eq!(pick.stepped(true).stepped(true).stepped(true).at(), 2);
        assert_eq!(Pick::first_of(0).stepped(true).at(), 0);
    }

    #[test]
    fn a_pick_is_kept_among_the_rows_there_are() {
        assert_eq!(Pick::first_of(3).picking(5).at(), 0);
        assert_eq!(Pick::first_of(3).picking(2).over(2).at(), 1);
        assert_eq!(Pick::first_of(1).over(4).picking(3).at(), 3);
        assert_eq!(Pick::first_of(4).over(2).at(), 0);
    }

    /// Headings at either end and in the middle: the pick never rests on
    /// one, and stays put where only headings lie ahead.
    #[test]
    fn a_pick_passes_over_the_rows_it_skips() {
        let skipped = Skipped(vec![true, false, true, true, false, true]);
        let first = Pick::first_past(6, &skipped);
        assert_eq!(first.at(), 1);

        let onward = first.stepped_past(true, Some(&skipped));
        assert_eq!(onward.at(), 4);
        assert_eq!(onward.stepped_past(true, Some(&skipped)).at(), 4);
        assert_eq!(onward.stepped_past(false, Some(&skipped)).at(), 1);
        assert_eq!(first.stepped_past(false, Some(&skipped)).at(), 1);
        assert_eq!(first.stepped_past(true, None).at(), 2);
    }

    /// A page lands past a skipped row the way it moved, or back where
    /// only skipped rows lie ahead; the edges are a page as long as the list.
    #[test]
    fn a_page_lands_on_a_row_that_can_be_picked() {
        let skipped = Skipped(vec![true, false, false, true, false, true]);
        let first = Pick::first_past(6, &skipped);

        assert_eq!(first.paged(true, 2, Some(&skipped)).at(), 4);
        assert_eq!(first.paged(true, 9, Some(&skipped)).at(), 4);
        assert_eq!(first.paged(true, usize::MAX, Some(&skipped)).at(), 4);
        let last = first.paged(true, usize::MAX, Some(&skipped));
        assert_eq!(last.paged(false, usize::MAX, Some(&skipped)).at(), 1);
        assert_eq!(last.paged(false, 1, Some(&skipped)).at(), 2);
        assert_eq!(Pick::first_of(4).paged(true, 2, None).at(), 2);
    }

    /// The rows scroll as far as the pick and no further, and it alone is
    /// drawn as picked.
    #[test]
    fn the_rows_in_view_follow_the_pick() {
        let picked = Style::new().add_modifier(Modifier::REVERSED);
        let mut top = ListTop(0);
        let mut rows = |at| {
            let pick = Pick::first_of(6).picking(at);
            rows_in_view(&mut top, pick, 3, picked, |at| Line::raw(at.to_string()))
        };
        let drawn = |texts: [&'static str; 3], at: usize| {
            let mut lines = texts.map(Line::raw).to_vec();
            lines[at] = lines[at].clone().patch_style(picked);
            lines
        };

        assert_eq!(rows(4), drawn(["2", "3", "4"], 2));
        assert_eq!(rows(3), drawn(["2", "3", "4"], 1), "it moved unasked");
        assert_eq!(rows(0), drawn(["0", "1", "2"], 0));
    }

    #[test]
    fn what_is_in_view_is_cut_to_the_rows_there_are() {
        assert_eq!(ListTop(2).in_view(5, 4), 2..4);
        assert_eq!(ListTop(6).in_view(5, 4), 4..4);
        assert_eq!(ListTop(0).in_view(3, 10), 0..3);
    }
}

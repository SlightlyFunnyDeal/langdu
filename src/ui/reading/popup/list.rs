//! The list of the dictionaries holding the word, opened by a click on the
//! name on the card's foot: picking one switches the card to it, as `d`
//! steps to it. Its last row opens the Dictionaries tab instead, where there
//! is one.

use std::borrow::Cow;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Component, On, Query, Ref, Res, ResMut};
use bevy_ecs::system::{In, SystemParam};
use bevy_ui::{Node, PositionType, Val};
use plurimus::bevy_picking::events::PointerClick;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::text::Line;
use plurimus::terminal::CellSize;
use plurimus::ui::ComputedWidgetArea;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use super::CORNER;
use crate::common::command::{Args, IN_A_PAGE, Outcome, other};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::{BodyRect, fixed};
use crate::ui::chrome::mouse::clicked_row;
use crate::ui::chrome::overlay::{
    BORDER, ListRows, ListTop, PADDING, Pick, Standing, rows_in_view, spawn_pick_list,
};
use crate::ui::chrome::theme::Look;
use crate::ui::reading::card::Chosen;
use crate::ui::text::display_width;

/// The list's overlay.
#[derive(Component, Debug, Default)]
pub struct CardListRoot;

/// The list itself: the names of the dictionaries holding the word, and
/// which of them the card shows; a row after them opens the Dictionaries
/// tab.
#[derive(Component, Debug)]
pub struct CardList {
    names: Vec<String>,
    shown: usize,
}

/// Whether there is a Dictionaries tab to open, which a page of a browser has
/// not.
const HAS_TAB: bool = !IN_A_PAGE;

/// What marks the dictionary the card shows.
const SHOWN: &str = "› ";

/// The most rows the list shows before it scrolls.
const MOST_ROWS: usize = 8;

/// What opening the list reaches.
#[derive(SystemParam)]
pub struct Opening<'w, 's> {
    standing: Standing<'w, 's, CardListRoot>,
    body: Res<'w, BodyRect>,
}

impl Opening<'_, '_> {
    /// Opens the list of `names`, the one at `shown` marked, rising from
    /// the card's foot at `foot` with its left edge over column `from`.
    pub(super) fn open(
        &mut self,
        commands: &mut Commands,
        (foot, from): (Rect, u16),
        names: Vec<String>,
        shown: usize,
    ) {
        let manage = if HAS_TAB {
            display_width(&t!("card.manage-dictionaries"))
        } else {
            0
        };
        let widest = (names.iter())
            .map(|name| display_width(name))
            .fold(manage, u16::max);
        let frame = 2 * (BORDER + PADDING);
        let cols = widest + display_width(SHOWN) + frame;
        let count = names.len() + usize::from(HAS_TAB);
        let rows = u16::try_from(count.min(MOST_ROWS)).unwrap_or(u16::MAX) + 2 * BORDER;
        let body = self.body.0;
        let left = foot.x + CORNER + from;
        let top = foot.bottom().saturating_sub(1).saturating_sub(rows);
        let placement = Node {
            position_type: PositionType::Absolute,
            left: Val::Em(f32::from(left.saturating_sub(body.x + BORDER))),
            top: Val::Rem(f32::from(top.saturating_sub(body.y))),
            width: Val::Em(f32::from(cols)),
            height: Val::Rem(f32::from(rows)),
            ..Node::default()
        };
        let Some(inside) = self.standing.open(commands, Cow::Borrowed(""), placement) else {
            return;
        };
        let list = (
            CardList { names, shown },
            HoldsKeys(Holder::CardList),
            TakesKeys,
            Pick::first_of(count).picking(shown),
        );
        spawn_pick_list(commands, inside, list).observe(choose_clicked);
    }
}

/// What choosing a dictionary from the list reaches.
#[derive(SystemParam)]
pub struct Choosing<'w, 's> {
    chosen: ResMut<'w, Chosen>,
    standing: Standing<'w, 's, CardListRoot>,
    registry: Res<'w, Registry>,
    commands: Commands<'w, 's>,
}

impl Choosing<'_, '_> {
    /// Switches the card to the dictionary at row `at` of `list` and closes
    /// the list, or, on the row after them, opens the Dictionaries tab.
    fn choose(&mut self, list: &CardList, at: usize) {
        if let Some(name) = list.names.get(at) {
            self.chosen.0 = Some(name.clone());
        } else if at == list.names.len() {
            (self.registry).run_line(&mut self.commands, other::DICTIONARIES_OPEN.name);
        } else {
            return;
        }
        self.standing.close(&mut self.commands);
    }
}

/// Switches the card to the dictionary the list's pick is on.
pub fn choose_picked(
    _: In<Args>,
    lists: Query<(&CardList, &Pick)>,
    mut choosing: Choosing,
) -> Outcome {
    if let Some((list, pick)) = lists.iter().next() {
        choosing.choose(list, pick.at());
    }
    Outcome::Done
}

/// Switches the card to the dictionary clicked.
fn choose_clicked(
    click: On<PointerClick>,
    cell: Res<CellSize>,
    lists: Query<(&ComputedWidgetArea, &ListTop, &CardList)>,
    mut choosing: Choosing,
) {
    let Ok((area, top, list)) = lists.get(click.entity) else {
        return;
    };
    if let Some(row) = clicked_row(&click, *area, *top, *cell) {
        choosing.choose(list, row);
    }
}

/// Keeps the list showing the names, the card's own marked and the pick
/// picked out.
pub fn show_card_list(
    look: Look,
    mut lists: Query<(
        &CardList,
        &mut UiWidget,
        Ref<UiArea>,
        &mut ListTop,
        Ref<Pick>,
    )>,
) {
    for (list, mut widget, area, mut top, pick) in &mut lists {
        if !pick.is_changed() && !area.is_changed() && !look.is_changed() {
            continue;
        }
        let height = fixed(*area).height;
        let theme = look.theme();
        let manage = t!("card.manage-dictionaries");
        let lines = rows_in_view(&mut top, *pick, height, theme.picked, |at| {
            let mark = if at == list.shown { SHOWN } else { "  " };
            let name = list.names.get(at).map_or(&*manage, String::as_str);
            Line::raw(format!("{mark}{name}"))
        });
        *widget = ListRows::widget(lines, Line::raw(""));
    }
}

#[cfg(test)]
mod tests;

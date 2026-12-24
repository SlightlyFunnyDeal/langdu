//! What the pointer does to the page: a click focuses the word under it, a
//! second click opens the dictionary on it, a press anywhere else closes
//! the dictionary, and the wheel turns pages as the paging keys do.

use crate::common::command::{reading, words};
use bevy_ecs::prelude::{
    Commands, Entity, EntityCommands, MessageReader, On, Query, Res, ResMut, With,
};
use bevy_ecs::system::SystemParam;
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::hover::Hovered;
use plurimus::bevy_picking::pointer::{PointerAction, PointerButton, PointerInput};
use plurimus::terminal::CellSize;
use plurimus::ui::ComputedWidgetArea;
use plurimus::ui::pointer::pointer_cell;
use plurimus::ui::scroll::{ScrollBy, WheelReceptive};

use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::layout::Slot;
use crate::ui::chrome::mouse::{clicked_row, is_double, notch};
use crate::ui::chrome::overlay::ListTop;
use crate::ui::reading::navigate::Focus;
use crate::ui::reading::page::Paged;
use crate::ui::reading::parts::longest_at;
use crate::ui::reading::popup::{CardListRoot, Looking, Popup};
use crate::ui::reading::state::Reading;
use crate::ui::reading::welcome::{Equipment, way_in_at};
use crate::ui::settings::Preferences;

/// What the paging keys run, which is what a notch does.
const NEXT_PAGE: &str = reading::PAGE_NEXT.name;
const PREVIOUS_PAGE: &str = reading::PAGE_PREVIOUS.name;

/// What the dictionary key runs.
const DICTIONARY: &str = words::DICTIONARY_TOGGLE.name;

/// Makes a slot of the reader's a pick the wheel turns pages over.
pub fn turn_on_wheel(slot: &mut EntityCommands) {
    slot.insert(WheelReceptive).observe(handle_wheel);
}

/// Makes the page such a pick, and one a click focuses a word on.
pub fn answer_pointer(page: &mut EntityCommands) {
    turn_on_wheel(page);
    page.observe(handle_page_click);
}

fn handle_wheel(scrolled: On<ScrollBy>, registry: Res<Registry>, mut commands: Commands) {
    if let Some(onward) = notch(&scrolled) {
        let line = if onward { NEXT_PAGE } else { PREVIOUS_PAGE };
        registry.run_line(&mut commands, line);
    }
}

/// What a click on the page reaches.
#[derive(SystemParam)]
struct Tapping<'w, 's> {
    cell: Res<'w, CellSize>,
    reading: Res<'w, Reading>,
    registry: Res<'w, Registry>,
    preferences: Res<'w, Preferences>,
    equipment: Res<'w, Equipment>,
    focus: ResMut<'w, Focus>,
    areas: Query<'w, 's, &'static ComputedWidgetArea>,
}

/// Focuses the word clicked, and opens the dictionary on a second click
/// on the word the first one focused, as its key does. A click inside the
/// focused word narrows it to the longest part starting where it landed, or
/// widens it to the whole word on its first character. Over the welcome, a
/// click on a way in runs it; for a finger, one tap looks a word up.
fn handle_page_click(
    click: On<PointerClick>,
    mut tapping: Tapping,
    paged: Paged,
    mut looking: Looking,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let at = pointer_cell(&click.pointer, *tapping.cell);
    if paged.page().is_none() {
        let row = tapping
            .areas
            .get(click.entity)
            .ok()
            .and_then(|area| clicked_row(&click, *area, ListTop::default(), *tapping.cell));
        if let Some(way_in) = row.and_then(|row| way_in_at(row, &tapping.equipment)) {
            tapping.registry.run_line(&mut commands, way_in);
        }
        return;
    }
    let found = paged.word_drawn_at(&tapping.reading, at);
    if tapping.preferences.settings().touch {
        tap(found, &mut tapping, &mut looking);
        return;
    }
    let Some((word, byte)) = found else {
        return;
    };
    let is_focused = tapping.focus.index() == Some(word);
    if is_double(&click, is_focused) {
        tapping.registry.run_line(&mut commands, DICTIONARY);
    } else if !is_focused {
        tapping.focus.move_to(word);
    } else {
        narrow(&mut tapping, byte);
    }
}

/// A finger's tap: on blank page it closes the card; on another word it
/// focuses that word and opens the card on it, which follows the focus;
/// on the focused word it opens the card, or narrows the word while the
/// card stands. Untimed, so a slow second tap means what a quick one does.
fn tap(found: Option<(usize, usize)>, tapping: &mut Tapping, looking: &mut Looking) {
    let Some((word, byte)) = found else {
        looking.close();
        return;
    };
    let is_focused = tapping.focus.index() == Some(word);
    if !is_focused {
        tapping.focus.move_to(word);
        looking.open();
    } else if looking.is_open() {
        narrow(tapping, byte);
    } else {
        looking.open();
    }
}

/// Narrows the focused word to its longest part starting at `byte`, or
/// widens it to the whole word on its first character.
fn narrow(tapping: &mut Tapping, byte: usize) {
    let Some(whole) = tapping.focus.word(&tapping.reading) else {
        return;
    };
    let part = longest_at(&tapping.reading, &whole, byte);
    if tapping.focus.part() != part.as_ref() {
        tapping.focus.narrow_to(part);
    }
}

/// Closes the dictionary on a press anywhere but on it. A press on the row
/// along the bottom is the row's to answer, since its buttons act on the
/// card; a finger's on the page is the page's, a tap on a word moving the
/// card; and one while the card's list of dictionaries stands is the
/// list's, which closes itself.
pub fn close_popup_outside(
    mut inputs: MessageReader<PointerInput>,
    popups: Query<(Entity, &Hovered), With<Popup>>,
    (slots, preferences): (Query<(&Slot, &Hovered)>, Res<Preferences>),
    lists: Query<(), With<CardListRoot>>,
    mut commands: Commands,
) {
    let is_pressed = inputs
        .read()
        .any(|input| matches!(input.action, PointerAction::Press(PointerButton::Primary)));
    if !is_pressed || !lists.is_empty() {
        return;
    }
    let is_touch = preferences.settings().touch;
    let is_spared = slots.iter().any(|(slot, hovered)| {
        hovered.get() && (*slot == Slot::Hints || (is_touch && *slot == Slot::Page))
    });
    if is_spared {
        return;
    }
    for (popup, hovered) in &popups {
        if !hovered.get() {
            commands.entity(popup).despawn();
        }
    }
}

#[cfg(test)]
mod tests;

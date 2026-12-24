//! The switcher on the card's foot: its arrows step through the
//! dictionaries holding the word.

use crate::common::command::words;
use std::ops::Range;

use bevy_ecs::prelude::{Commands, Mut, On, Query, Res};
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::pointer::PointerButton;
use plurimus::ratatui_core::text::Line;
use plurimus::terminal::CellSize;
use plurimus::ui::ComputedWidgetArea;
use plurimus::ui::pointer::pointer_cell;

use super::list::Opening;
use super::{CORNER, Popup};
use crate::reader::Found;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::theme::Theme;
use crate::ui::reading::card::{Places, Switcher, switcher};

/// Where the switcher's parts are, and the dictionaries its name lists.
#[derive(Debug)]
pub(super) struct Parts {
    places: Places,
    /// The dictionaries holding the word, and which the card shows.
    names: Vec<String>,
    at: usize,
}

/// What the switcher's arrows run: `D` and `d`'s commands.
const STEP_BACK: &str = words::DICTIONARY_PREVIOUS.name;
const STEP_ON: &str = words::DICTIONARY_NEXT.name;

/// Steps through the dictionaries on a click on one of the switcher's
/// arrows, on the card's foot, and opens the list of them on a click on
/// its name.
pub(super) fn switch_on_click(
    click: On<PointerClick>,
    (cell, registry): (Res<CellSize>, Res<Registry>),
    popups: Query<(&ComputedWidgetArea, &Popup)>,
    mut commands: Commands,
    mut opening: Opening,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let Ok((area, popup)) = popups.get(click.entity) else {
        return;
    };
    let Some(Parts {
        places,
        names,
        at: shown,
    }) = &popup.switch
    else {
        return;
    };
    let at = pointer_cell(&click.pointer, *cell);
    if at.y != area.0.bottom().saturating_sub(1) {
        return;
    }
    let column = at.x.saturating_sub(area.0.x + CORNER);
    let hits = |part: &Option<Range<u16>>| part.as_ref().is_some_and(|part| part.contains(&column));
    if hits(&places.back) {
        registry.run_line(&mut commands, STEP_BACK);
    } else if hits(&places.on) {
        registry.run_line(&mut commands, STEP_ON);
    } else if places.name.contains(&column) {
        let foot = (area.0, places.name.start);
        opening.open(&mut commands, foot, names.clone(), *shown);
    }
}

/// The switcher for `found`, the one at `at` named, with where its parts
/// stand kept on `popup` for a click to find.
pub(super) fn foot(
    popup: &mut Mut<Popup>,
    found: &[Found<'_>],
    at: usize,
    theme: &Theme,
) -> Option<Line<'static>> {
    let Switcher { line, places } = switcher(found, at, theme)?;
    let names = (found.iter())
        .map(|found| found.dictionary.to_owned())
        .collect();
    popup.switch = Some(Parts { places, names, at });
    Some(line)
}

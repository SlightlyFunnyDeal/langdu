//! The help: every key there is, those of whatever held the keyboard
//! first, narrowed by what is typed.
//!
//! It reads the bindings through the same accessor the keys fire through
//! and the hint bar names them from, so what it lists is what a key does.

mod rows;

use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Commands, Component, Query, Ref, Res, ResMut, Resource, With};
use bevy_ecs::system::{In, SystemParam};
use plurimus::ratatui_core::text::{Line, Span};
use plurimus::text::TextInput;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::common::command::{Args, Outcome};
use crate::ui::chrome::form::placeholder;
pub use crate::ui::chrome::help::rows::{HelpRow, help_rows};
use crate::ui::chrome::keys::{Holder, Holders, HoldsKeys, Keys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::pick_clicked;
use crate::ui::chrome::overlay::{
    ListRows, ListTop, Pick, Standing, rows_in_view, shared, spawn_input_list,
};
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::text::{clipped_end, display_width, padded};

/// Cells a key takes in its column, before what it does.
const KEY_COLS: u16 = 12;

/// Cells a key row is set in from its area's name.
const INDENT: &str = "  ";

/// The help's root; the filter and the list are its children.
#[derive(Component, Debug, Default)]
pub struct HelpRoot;

/// The line a filter is typed into.
#[derive(Component, Debug)]
pub struct HelpInput;

/// The list under it.
#[derive(Component, Debug)]
pub struct HelpRows;

/// What the help is showing: over what it was opened, what has been
/// typed, and the rows that leaves; which of them is picked is its list's.
#[derive(Debug, Default, Resource)]
pub struct Help {
    over: Option<Holder>,
    line: String,
    rows: Vec<HelpRow>,
}

impl Help {
    /// The rows listed, which is what a test reads.
    #[cfg(test)]
    pub fn rows(&self) -> &[HelpRow] {
        &self.rows
    }
}

/// Everything opening the help needs.
#[derive(SystemParam)]
pub struct Opening<'w, 's> {
    commands: Commands<'w, 's>,
    standing: Standing<'w, 's, HelpRoot>,
    holders: Holders<'w, 's>,
    help: ResMut<'w, Help>,
    keys: Res<'w, Keys>,
}

/// Opens the help over whatever holds the keyboard, listing its keys first.
pub fn open_help(_: In<Args>, mut opening: Opening) -> Outcome {
    let over = opening.holders.of(opening.standing.focused());
    let commands = &mut opening.commands;
    let Some(inside) = opening.standing.open(commands, t!("help.title"), shared()) else {
        return Outcome::Done;
    };
    let rows = help_rows(over, "", opening.keys.bindings());
    let parts = (
        (
            HelpInput,
            HoldsKeys(Holder::Help),
            placeholder(&t!("help.hint")),
        ),
        (HelpRows, Pick::first_of(rows.len())),
    );
    *opening.help = Help {
        over: Some(over),
        line: String::new(),
        rows,
    };
    let (_, list) = spawn_input_list(commands, inside, parts);
    commands.entity(list).observe(pick_clicked);
    Outcome::Done
}

/// Narrows the list to what has been typed, written through a comparison
/// so a frame in which nothing was typed rebuilds nothing.
pub fn track_help(
    inputs: Query<&TextInput, With<HelpInput>>,
    mut lists: Query<&mut Pick, With<HelpRows>>,
    keys: Res<Keys>,
    mut help: ResMut<Help>,
) {
    let (Some(typed), Some(over)) = (inputs.iter().next(), help.over) else {
        return;
    };
    if help.line != typed.value() {
        let line = typed.value().to_owned();
        help.rows = help_rows(over, &line, keys.bindings());
        help.line = line;
        for mut pick in &mut lists {
            pick.set_if_neq(Pick::first_of(help.rows.len()));
        }
    }
}

/// Keeps the list showing what is listed, building only the rows in view.
pub fn show_help(
    help: Res<Help>,
    look: Look,
    mut lists: Query<(&mut UiWidget, Ref<UiArea>, &mut ListTop, Ref<Pick>), With<HelpRows>>,
) {
    let Ok((mut widget, area, mut top, pick)) = lists.single_mut() else {
        return;
    };
    if !help.is_changed() && !look.is_changed() && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let area = fixed(*area);
    let theme = look.theme();
    let lines = rows_in_view(&mut top, *pick, area.height, theme.picked, |at| {
        line_for(&help.rows[at], area.width, &theme)
    });
    *widget = ListRows::widget(lines, Line::styled(t!("help.nothing-matches"), theme.doc));
}

/// One row, the doc cut to what `width` leaves of it.
fn line_for(row: &HelpRow, width: u16, theme: &Theme) -> Line<'static> {
    match row {
        HelpRow::Area(name) => Line::styled(name.clone(), theme.heading),
        HelpRow::Key { keys, doc } => {
            let keys = padded(keys, KEY_COLS);
            let taken = display_width(INDENT) + display_width(&keys);
            let doc = clipped_end(doc, width.saturating_sub(taken));
            Line::from(vec![
                Span::raw(INDENT),
                Span::styled(keys, theme.hint_key),
                Span::styled(doc, theme.doc),
            ])
        }
    }
}

#[cfg(test)]
mod tests;

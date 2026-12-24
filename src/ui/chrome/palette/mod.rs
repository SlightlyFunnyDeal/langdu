//! The command palette: a line to type a command into, and what it offers.
//!
//! Opening it is itself a command, so the key that opens it is a binding
//! like any other and a typed line reaches the world exactly where a chord
//! does. What is typed is the whole vocabulary: nothing is reachable here
//! that a key could not also run.

pub mod suggest;
pub mod view;

use bevy_ecs::prelude::{Commands, Entity, On, Query, Res, ResMut, Resource, With};
use bevy_ecs::system::{In, SystemParam};
use plurimus::text::{Submit, TextInput};

use crate::common::command::find;

use crate::common::command::{Args, Outcome};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::command::state::Available;
use crate::ui::chrome::overlay::{Pick, Standing};
use crate::ui::chrome::palette::suggest::{Ranking, Suggestion, Suggestions};
use crate::ui::chrome::palette::view::{PaletteInput, PaletteRoot, PaletteRows, spawn_palette};
use crate::ui::chrome::toast::Toasts;
use rust_i18n::t;

/// Whether a command is being typed, and what has been typed of it.
///
/// The line is kept beside the field rather than read from it, so that what
/// the offered rows are rebuilt from is one value with one change tick,
/// rather than a component every row would have to ask about.
#[derive(Debug, Default, Resource)]
pub struct Palette {
    line: String,
    is_open: bool,
}

impl Palette {
    /// Whether the palette is showing.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.is_open
    }

    /// What has been typed into it.
    #[must_use]
    pub fn line(&self) -> &str {
        &self.line
    }
}

/// Opens the palette.
pub fn open_palette(
    _: In<Args>,
    mut commands: Commands,
    mut standing: Standing<PaletteRoot>,
) -> Outcome {
    spawn_palette(&mut commands, &mut standing);
    Outcome::Done
}

/// Keeps the line and the open flag current.
///
/// Written through a comparison, so a frame in which nothing was typed does
/// not mark the rows for rebuilding sixty times a second.
pub fn track_palette(inputs: Query<&TextInput, With<PaletteInput>>, mut palette: ResMut<Palette>) {
    let typed = inputs.iter().next();
    let is_open = typed.is_some();
    let line = typed.map_or("", TextInput::value);
    if palette.is_open != is_open || palette.line != line {
        palette.is_open = is_open;
        palette.line.clear();
        palette.line.push_str(line);
    }
}

/// Everything answering Enter needs.
#[derive(SystemParam)]
pub struct Prompt<'w, 's> {
    commands: Commands<'w, 's>,
    standing: Standing<'w, 's, PaletteRoot>,
    inputs: Query<'w, 's, Entity, With<PaletteInput>>,
    registry: Res<'w, Registry>,
    toasts: ResMut<'w, Toasts>,
}

impl Prompt<'_, '_> {
    /// Closes the palette and gives the keyboard back to whatever held it:
    /// opened over the paste box, it hands the box back rather than leave
    /// the reader typing into nothing.
    fn close(&mut self) {
        self.standing.close(&mut self.commands);
    }

    /// Writes `line` into the field, for a row picked that still wants an
    /// argument: the component is replaced rather than edited, a field
    /// having no way to be told what it now holds.
    fn fill(&mut self, line: &str) {
        if let Some(input) = self.inputs.iter().next() {
            self.commands
                .entity(input)
                .insert(TextInput::new(format!("{line} ")));
        }
    }

    /// Runs `line`, closing the palette if it named something.
    ///
    /// A line naming nothing leaves the palette open over what was typed,
    /// there being nowhere else to correct it.
    fn run(&mut self, line: &str) {
        let Some((token, args)) = Args::split(line) else {
            self.close();
            return;
        };
        let Some(command) = find(token) else {
            self.toasts
                .warn(t!("palette.no-such-command", token = token));
            return;
        };
        self.close();
        self.registry.run(&mut self.commands, command, args);
    }
}

/// Answers Enter by the line as the field holds it.
///
/// What is typed in one burst with the Enter after it is in the field
/// before the rows are rebuilt, so a line the rows do not list yet is
/// answered by the first row it offers.
// shortcut: an arrow in the same burst moves the old rows' pick and is
// lost, until the rows are rebuilt as the field changes.
fn submit_typed(
    submitted: On<Submit>,
    (palette, suggestions): (Res<Palette>, Res<Suggestions>),
    picks: Query<&Pick, With<PaletteRows>>,
    (available, mut ranking): (Res<Available>, ResMut<Ranking>),
    mut prompt: Prompt,
) {
    let line = &submitted.value;
    if line == palette.line() {
        let picked = (picks.iter().next()).and_then(|pick| suggestions.rows().get(pick.at()));
        submit(picked, line, &mut prompt);
    } else {
        let first = ranking.first_for(&available, line);
        submit(first.as_ref(), line, &mut prompt);
    }
}

/// What `Enter` means, which depends on the row it lands on: a command
/// still owing an argument is filled in rather than run, so one key both
/// completes and asks.
///
/// With no row to land on, the line itself is what was asked for. That is
/// what answers a query matching nothing - saying so is more use than a
/// key that appears not to work - and what closes an empty palette.
fn submit(picked: Option<&Suggestion>, line: &str, prompt: &mut Prompt) {
    match picked {
        Some(picked) if picked.wants_an_argument => prompt.fill(&picked.line),
        Some(picked) => prompt.run(&picked.line),
        None => prompt.run(line),
    }
}

#[cfg(test)]
mod tests;

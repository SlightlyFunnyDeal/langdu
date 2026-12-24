//! What the palette looks like: the box, the line, and the rows under it.

use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Commands, Component, On, Query, Ref, Res, With};
use plurimus::bevy_picking::events::PointerClick;
use plurimus::ratatui_core::style::Style;
use plurimus::ratatui_core::text::{Line, Span};
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use super::{Palette, Prompt, submit, submit_typed};
use crate::ui::chrome::form::placeholder;
use crate::ui::chrome::keys::{Holder, HoldsKeys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::{RowClicks, Taps};
use crate::ui::chrome::overlay::{ListRows, ListTop, Pick, Standing, shared, spawn_input_list};
use crate::ui::chrome::palette::suggest::Suggestions;
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::text::{clipped_end, display_width, padded};

/// The palette's root; the line and the rows are its children.
#[derive(Component, Debug, Default)]
pub struct PaletteRoot;

/// The line a command is typed into.
#[derive(Component, Debug)]
pub struct PaletteInput;

/// The rows offered under it.
#[derive(Component, Debug)]
pub struct PaletteRows;

/// What separates a row's columns: its command, its key, and what it says
/// of itself.
const COLUMN_GAP: &str = "  ";

/// Spawns the box, the line, and the rows.
pub fn spawn_palette(commands: &mut Commands, standing: &mut Standing<PaletteRoot>) {
    let Some(inside) = standing.open(commands, t!("palette.title"), shared()) else {
        return;
    };
    let field = (
        PaletteInput,
        HoldsKeys(Holder::Palette),
        placeholder(&t!("palette.hint")),
    );
    let (field, list) = spawn_input_list(commands, inside, (field, (PaletteRows, Pick::default())));
    commands.entity(field).observe(submit_typed);
    commands.entity(list).observe(handle_rows_click);
}

/// Keeps the rows showing what is offered, building only those in view.
pub fn show_palette(
    suggestions: Res<Suggestions>,
    look: Look,
    mut rows: Query<(&mut UiWidget, Ref<UiArea>, &mut ListTop, Ref<Pick>), With<PaletteRows>>,
) {
    let Ok((mut widget, area, mut top, pick)) = rows.single_mut() else {
        return;
    };
    if !suggestions.is_changed() && !look.is_changed() && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let area = fixed(*area);
    let height = usize::from(area.height);
    let picked = pick.at();
    top.set_if_neq(top.showing(picked, height));
    let theme = look.theme();
    let lines = top
        .in_view(height, suggestions.rows().len())
        .map(|at| Line::from(spans(&suggestions, at, at == picked, (area.width, &theme))))
        .collect();
    *widget = ListRows::widget(lines, Line::default());
}

/// Picks the row clicked, and does with one gone to what Enter would.
fn handle_rows_click(
    click: On<PointerClick>,
    mut clicks: RowClicks,
    (palette, suggestions): (Res<Palette>, Res<Suggestions>),
    mut prompt: Prompt,
) {
    if let Some(row) = clicks.pick_or_go(&click, Taps::Any)
        && let Some(picked) = suggestions.rows().get(row)
    {
        submit(Some(picked), palette.line(), &mut prompt);
    }
}

/// One row: what it runs, its key, and what it says of itself in the room
/// left, in columns as wide as the widest row's.
///
/// A command the reader cannot run right now is offered dimmed rather than
/// hidden, since what is missing is a text or an open box - something they
/// can go and have - and a list that changed length as they read would be
/// harder to learn than one that greys.
fn spans(
    suggestions: &Suggestions,
    at: usize,
    is_picked: bool,
    (width, theme): (u16, &Theme),
) -> Vec<Span<'static>> {
    let row = &suggestions.rows()[at];
    let mut style = Style::default();
    if is_picked {
        style = style.patch(theme.picked);
    }
    if !row.is_available {
        style = style.patch(theme.unavailable);
    }
    let (label_cols, badge_cols) = suggestions.columns();
    let label = padded(&row.label, label_cols);
    let badge = padded(&suggestions.badges()[at], badge_cols);
    let taken = display_width(&label) + display_width(&badge) + display_width(COLUMN_GAP) * 2;
    let doc = clipped_end(&row.doc, width.saturating_sub(taken));
    vec![
        Span::styled(format!("{label}{COLUMN_GAP}"), style),
        Span::styled(format!("{badge}{COLUMN_GAP}"), style.patch(theme.hint_key)),
        Span::styled(doc, style.patch(theme.doc)),
    ]
}

#[cfg(test)]
mod tests;

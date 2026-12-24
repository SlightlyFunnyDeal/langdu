//! What the palette is currently offering.
//!
//! The ranking itself is shared; what is here is the state a frame keeps
//! it in and the system that rebuilds it whenever the line or what the
//! reader holds moves.

use crate::common::matching::Fuzzy;
pub use crate::common::suggest::Suggestion;
use crate::common::suggest::suggestions_for;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Added, Query, Res, ResMut, Resource, With};

use crate::ui::chrome::command::state::Available;
use crate::ui::chrome::keys::Keys;
use crate::ui::chrome::overlay::Pick;
use crate::ui::chrome::palette::Palette;
use crate::ui::chrome::palette::view::PaletteRows;
use crate::ui::text::display_width;

/// The scoring engine, kept as a resource because building one allocates a
/// slab worth keeping between keystrokes.
#[derive(Debug, Default, Resource)]
pub struct Ranking(Fuzzy);

impl Ranking {
    /// The row `line` offers first, for a line the rows do not list yet.
    pub fn first_for(&mut self, available: &Available, line: &str) -> Option<Suggestion> {
        suggestions_for(&mut self.0, available, line)
            .into_iter()
            .next()
    }
}

/// The rows currently offered, best first, each with the key that runs it;
/// which of them is picked is their list's.
#[derive(Debug, Default, Resource)]
pub struct Suggestions {
    rows: Vec<Suggestion>,
    badges: Vec<String>,
    columns: (u16, u16),
}

impl Suggestions {
    /// The rows, best first.
    #[must_use]
    pub fn rows(&self) -> &[Suggestion] {
        &self.rows
    }

    /// The key that runs each row, spelled, beside it.
    #[must_use]
    pub fn badges(&self) -> &[String] {
        &self.badges
    }

    /// How wide the widest row's name and key are, which every row's
    /// columns are padded to.
    #[must_use]
    pub const fn columns(&self) -> (u16, u16) {
        self.columns
    }
}

/// Rebuilds the rows whenever the line or what the reader holds moves,
/// with the key that runs each and the width of the columns they make, and
/// picks the first.
///
/// For a list just spawned too: one closed and opened again between two
/// frames leaves the line as it was.
pub fn suggest(
    (palette, available, keys): (Res<Palette>, Res<Available>, Res<Keys>),
    mut ranking: ResMut<Ranking>,
    mut suggestions: ResMut<Suggestions>,
    (opened, mut picks): (
        Query<(), Added<PaletteRows>>,
        Query<&mut Pick, With<PaletteRows>>,
    ),
) {
    if !palette.is_changed() && !available.is_changed() && opened.is_empty() {
        return;
    }
    let rows = if palette.is_open() {
        suggestions_for(&mut ranking.0, &available, palette.line())
    } else {
        Vec::new()
    };
    let badges: Vec<String> = rows
        .iter()
        .map(|row| keys.key_for(&row.line).unwrap_or_default())
        .collect();
    let label_cols = rows.iter().map(|row| display_width(&row.label)).max();
    let badge_cols = badges.iter().map(|badge| display_width(badge)).max();
    let columns = (label_cols.unwrap_or(0), badge_cols.unwrap_or(0));
    for mut pick in &mut picks {
        pick.set_if_neq(Pick::first_of(rows.len()));
    }
    *suggestions = Suggestions {
        rows,
        badges,
        columns,
    };
}

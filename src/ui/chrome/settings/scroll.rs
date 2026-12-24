//! Keeping the row in hand in view when the form's lines overflow its box:
//! the lines above and below the window are not drawn, and a heading is
//! kept with the first row under it.

use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, Entity, Query, Ref, ResMut, With, Without};
use bevy_ui::{Display, Node, PositionType, Val};
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::widget::{UiArea, UiWidget};

use super::{Field, Form, SettingsForm};
use crate::ui::chrome::layout::{fixed, placed, set_display};

/// Where a line stands in the form, and the row it sets, if it sets one.
#[derive(Debug, Clone, Copy, Component)]
pub struct FormLine {
    /// Its place, from the top.
    pub at: usize,
    /// The row it is; none for a heading or a note.
    pub field: Option<Field>,
}

/// The first line a window `height` lines tall shows to keep `form`'s
/// row in view, moved as little as it can be from where it stood: none
/// for a window of no lines, or a row not among them.
fn window_top(lines: &[FormLine], form: &Form, height: usize) -> Option<usize> {
    if height == 0 {
        return None;
    }
    let cursor = lines.iter().find(|line| line.field == Some(form.at))?.at;
    let last_field = (lines.iter().filter(|line| line.field.is_some()))
        .map(|line| line.at)
        .max()?;
    let is_headed = (lines.iter()).any(|line| line.at + 1 == cursor && line.field.is_none());
    let bottom_top = lines.len().saturating_sub(height);
    let mut top = form.top.min(bottom_top);
    let first = cursor.saturating_sub(usize::from(is_headed));
    if first < top {
        top = first;
    } else if cursor >= top + height {
        top = cursor + 1 - height;
    }
    if cursor == last_field {
        top = top.max(bottom_top);
    }
    Some(top)
}

/// The mark at the form's foot that more lines stand below the window.
#[derive(Debug, Component)]
pub struct MoreBelow;

/// What the mark says.
const MORE_BELOW: &str = "▼";

/// Spawns the mark, hidden until lines stand below, in the form's last
/// cell on its last row.
pub fn spawn_more_below(commands: &mut Commands, form: Entity) {
    commands.spawn((
        MoreBelow,
        UiWidget::new(Paragraph::new(MORE_BELOW)),
        placed(),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            right: Val::ZERO,
            bottom: Val::ZERO,
            width: Val::Em(1.0),
            height: Val::Rem(1.0),
            ..Node::default()
        },
        ChildOf(form),
    ));
}

/// Draws the lines the window holds, moving it to keep the row in hand in
/// view: one above it when that is its heading, and every line after the
/// last row once the last row is in hand. The mark shows while lines
/// stand below it.
pub fn scroll_settings(
    mut form: ResMut<Form>,
    forms: Query<Ref<UiArea>, With<SettingsForm>>,
    mut lines: Query<(&FormLine, &mut Node), Without<MoreBelow>>,
    mut marks: Query<&mut Node, (With<MoreBelow>, Without<FormLine>)>,
) {
    let Ok(area) = forms.single() else {
        return;
    };
    if !form.is_changed() && !area.is_changed() {
        return;
    }
    let height = usize::from(fixed(*area).height);
    let placed: Vec<FormLine> = lines.iter().map(|(line, _)| *line).collect();
    let total = placed.len();
    let Some(top) = window_top(&placed, &form, height) else {
        return;
    };
    // Unseen by change detection: the rows are drawn from the row in hand,
    // not from where the window stands, and would be drawn again for it.
    form.bypass_change_detection().top = top;
    for (line, mut node) in &mut lines {
        set_display(&mut node, (top..top + height).contains(&line.at));
    }
    for mut node in &mut marks {
        set_display(&mut node, top + height < total);
    }
}

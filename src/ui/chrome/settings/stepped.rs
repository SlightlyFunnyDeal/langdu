//! The rows stepped through between two arrows: the speed's, and every row of
//! a few choices where the form is too narrow for one of them side by side.

use std::borrow::Cow;

use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, Entity, Mut, Query, With, Without};
use bevy_ui::{FlexDirection, Node, Val};
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::ui::Hovered;
use plurimus::widget::UiWidget;
use plurimus::widgets::RadioGroup;

use super::Field;
use super::form::{chosen, handle_step_click};
use super::labels::choice_label;
use super::rows::{LABEL_CELLS, RADIO_GAP, Shown, radio_cells};
use crate::ui::chrome::layout::{cols, growing, placed, set_display};
use crate::ui::settings::Screen;
use crate::ui::text::display_width;

/// What holds a row's arrows and the value between them.
#[derive(Debug, Clone, Copy, Component)]
pub struct Stepper(Field);

/// What a row is set to, between its arrows.
#[derive(Debug, Clone, Copy, Component)]
pub struct StepValue(Field);

/// One of a row's two arrows, which a click steps it by.
#[derive(Debug, Clone, Copy, Component)]
pub struct StepArrow {
    /// The row it steps.
    pub field: Field,
    /// Whether it steps to what comes after, or faster.
    pub is_onward: bool,
}

/// What the arrows are drawn as, a cell each.
const BACK_ARROW: &str = "‹";
const ONWARD_ARROW: &str = "›";
const ARROW_CELLS: f32 = 1.0;

/// The cells the speed is centred in between its arrows: `1.75×` and a
/// cell clear either side.
const SPEED_CELLS: u16 = 7;

/// The cells kept clear either side of a choice between its arrows.
const CHOICE_CLEAR: u16 = 1;

/// Spawns `field`'s value between its two arrows, each a click away from a
/// step.
pub(super) fn spawn_stepper(commands: &mut Commands, row: Entity, field: Field) {
    let node = Node {
        flex_direction: FlexDirection::Row,
        ..growing()
    };
    let stepper = commands.spawn((Stepper(field), node, ChildOf(row))).id();
    let arrow = |commands: &mut Commands, is_onward: bool, drawn: &'static str| {
        commands
            .spawn((
                StepArrow { field, is_onward },
                UiWidget::new(Paragraph::new(drawn)),
                Hovered::default(),
                placed(),
                cols(ARROW_CELLS),
                ChildOf(stepper),
            ))
            .observe(handle_step_click);
    };
    arrow(commands, false, BACK_ARROW);
    commands.spawn((
        StepValue(field),
        UiWidget::default(),
        placed(),
        cols(0.0),
        ChildOf(stepper),
    ));
    arrow(commands, true, ONWARD_ARROW);
}

/// What each choice of `field` is called; nothing for a row not picked from
/// a few.
fn choices_of(field: Field) -> impl Iterator<Item = Cow<'static, str>> {
    (0..field.choices().unwrap_or(0)).map(move |at| choice_label(field, at))
}

/// Whether some row's choices on `screen` do not fit side by side in a form
/// `room` cells wide.
fn are_choices_cut(screen: Screen, room: u16) -> bool {
    Field::shown(screen).any(|field| {
        let taken: u16 = choices_of(field).map(|said| radio_cells(&said)).sum();
        LABEL_CELLS + taken > room + RADIO_GAP
    })
}

/// The cells `field`'s value is given: the same for each, so the arrows
/// stand still as it is stepped.
fn value_cells(field: Field) -> u16 {
    if field == Field::Speed {
        return SPEED_CELLS;
    }
    let widest = choices_of(field).map(|said| display_width(&said)).max();
    widest.unwrap_or(0) + 2 * CHOICE_CLEAR
}

/// The rows of choices, laid out as radios.
type Radios<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<RadioGroup>,
        With<Field>,
        Without<Stepper>,
        Without<StepValue>,
    ),
>;

/// Shows each stepped row's value, and the rows of choices stepped or as
/// radios: all of them one way, by what the form has room for.
pub fn show_steppers(
    shown: Shown,
    mut values: Query<(&StepValue, &mut UiWidget, &mut Node)>,
    mut steppers: Query<(&Stepper, &mut Node), Without<StepValue>>,
    mut radios: Radios,
) {
    if !shown.is_restated() {
        return;
    }
    let settings = shown.settings();
    for (StepValue(field), mut widget, mut node) in &mut values {
        let said = match field {
            Field::Speed => Cow::Owned(settings.speed.label()),
            _ => choice_label(*field, chosen(settings, *field)),
        };
        *widget = UiWidget::new(Paragraph::new(said).centered());
        set_width(&mut node, value_cells(*field));
    }
    let is_stepped = are_choices_cut(shown.screen(), shown.room());
    for (Stepper(field), mut node) in &mut steppers {
        set_display(&mut node, is_stepped || *field == Field::Speed);
    }
    for mut node in &mut radios {
        set_display(&mut node, !is_stepped);
    }
}

/// Makes `node` so many `cells` wide, where that changes it, since the form
/// is laid out again for it.
pub(super) fn set_width(node: &mut Mut<Node>, cells: u16) {
    let width = Val::Em(f32::from(cells));
    if node.width != width {
        node.width = width;
    }
}

//! The question asked before something that cannot be undone: a modal
//! over whatever asked it, with a cancel and a primary button.
//!
//! What the primary runs is handed over with the question, so the command
//! that asks and the work it asks about are two things: confirming runs
//! the work rather than the command again, which would only ask again.

use crate::common::command::{Args, Outcome};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{
    Commands, Component, Entity, On, Query, Res, ResMut, Resource, With, World,
};
use bevy_ecs::system::{In, SystemParam};
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_ui::{FlexDirection, JustifyContent, Node, UiRect, Val};
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::ui::Activate;
use plurimus::widget::UiWidget;
use plurimus::widgets::{button, button_width};
use rust_i18n::t;

use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::{BodyRect, cols, growing, placed, rows};
use crate::ui::chrome::overlay::{BORDER, PADDING, Standing, Stays, centred};
use crate::ui::reading::wrap::wrapped;
use crate::ui::text::display_width;

/// What the primary button runs once it is chosen.
type Then = Box<dyn FnOnce(&mut World) + Send + Sync>;

/// Widest the dialog gets, in a body as wide, so a long question wraps
/// rather than spanning the screen.
const MOST_WIDTH: u16 = 56;

/// Rows under the question: a blank one, and the buttons'.
const ANSWER_ROWS: u16 = 2;

/// The row the buttons stand on.
const BUTTON_ROWS: f32 = 1.0;

/// Cells between the two buttons, and between the last and the border.
const BUTTON_GAP: u16 = 2;

/// The dialog's root.
#[derive(Component, Debug, Default)]
pub struct ConfirmRoot;

/// One of its two buttons.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmButton {
    /// Leaves everything as it was.
    Cancel,
    /// Does what was asked about.
    Primary,
}

/// One question: what it is called, what it says, what its primary button
/// says, and what choosing it runs.
struct Asked {
    title: String,
    message: String,
    primary: String,
    then: Then,
    /// Whether what it asks about destroys something, which opens it on
    /// the cancel button so a reflexive Enter destroys nothing.
    is_destructive: bool,
}

impl Asked {
    fn new(
        title: impl Into<String>,
        message: impl Into<String>,
        primary: impl Into<String>,
        then: impl FnOnce(&mut World) + Send + Sync + 'static,
        is_destructive: bool,
    ) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            primary: primary.into(),
            then: Box::new(then),
            is_destructive,
        }
    }
}

/// The question standing, if one is.
#[derive(Default, Resource)]
pub struct Confirm {
    asked: Option<Asked>,
}

impl Confirm {
    /// Asks `message` under `title`, running `then` if `primary` is chosen.
    ///
    /// A question already standing is answered first: a second asked over
    /// it is dropped, or the button would say one thing and do another.
    pub fn ask(
        &mut self,
        title: impl Into<String>,
        message: impl Into<String>,
        primary: impl Into<String>,
        then: impl FnOnce(&mut World) + Send + Sync + 'static,
    ) {
        self.put(Asked::new(title, message, primary, then, false));
    }

    /// The same, for what cannot be got back: the dialog opens on the
    /// cancel button rather than the primary.
    pub fn ask_destructive(
        &mut self,
        title: impl Into<String>,
        message: impl Into<String>,
        primary: impl Into<String>,
        then: impl FnOnce(&mut World) + Send + Sync + 'static,
    ) {
        self.put(Asked::new(title, message, primary, then, true));
    }

    fn put(&mut self, asked: Asked) {
        if self.asked.is_none() {
            self.asked = Some(asked);
        }
    }

    /// Whether a question is standing, which is what a test reads.
    #[cfg(test)]
    pub const fn is_asking(&self) -> bool {
        self.asked.is_some()
    }
}

/// Everything putting the dialog up and taking it down touches.
#[derive(SystemParam)]
pub struct Dialog<'w, 's> {
    commands: Commands<'w, 's>,
    standing: Standing<'w, 's, ConfirmRoot>,
    body: Res<'w, BodyRect>,
}

/// Puts the dialog up when a question is asked and takes it down when it
/// is answered, giving the keyboard back to what held it.
pub fn show_confirm(confirm: Res<Confirm>, mut dialog: Dialog) {
    if !confirm.is_changed() {
        return;
    }
    let Some(asked) = confirm.asked.as_ref() else {
        dialog.standing.close(&mut dialog.commands);
        return;
    };
    spawn_dialog(&mut dialog, asked);
}

/// The dialog: the question over its two buttons, which a click outside
/// leaves standing, it being a question to answer.
fn spawn_dialog(dialog: &mut Dialog, asked: &Asked) {
    let cancel = t!("confirm.cancel");
    let buttons = button_cols(&cancel) + button_cols(&asked.primary) + BUTTON_GAP * 2;
    let widest = display_width(&asked.message)
        .max(display_width(&asked.title))
        .max(buttons);
    let frame = (BORDER + PADDING) * 2;
    let most = MOST_WIDTH.min(dialog.body.0.width).max(frame + 1);
    let width = (widest + frame).min(most);
    let lines = wrapped(std::slice::from_ref(&asked.message), width - frame);
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + ANSWER_ROWS + BORDER * 2;
    let commands = &mut dialog.commands;
    let title = asked.title.clone().into();
    let placement = (centred(width, height), Stays);
    let Some(inside) = dialog.standing.open(commands, title, placement) else {
        return;
    };
    commands.entity(inside).insert(HoldsKeys(Holder::Confirm));
    commands.spawn((
        UiWidget::new(Paragraph::new(lines.join("\n"))),
        placed(),
        growing(),
        ChildOf(inside),
    ));
    spawn_answers(commands, inside, asked, cancel.into_owned());
}

/// The two buttons along the foot of the dialog's box `inside`, the
/// primary at the right, the keyboard on the one a reflexive Enter should
/// choose.
fn spawn_answers(commands: &mut Commands, inside: Entity, asked: &Asked, cancel: String) {
    let gap = Val::Em(f32::from(BUTTON_GAP));
    let foot = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::FlexEnd,
                column_gap: gap,
                padding: UiRect::right(gap),
                flex_shrink: 0.0,
                ..rows(BUTTON_ROWS)
            },
            ChildOf(inside),
        ))
        .id();
    let cancel = spawn_button(commands, ConfirmButton::Cancel, cancel, foot);
    let primary = spawn_button(
        commands,
        ConfirmButton::Primary,
        asked.primary.clone(),
        foot,
    );
    let opened_on = if asked.is_destructive {
        cancel
    } else {
        primary
    };
    commands.entity(opened_on).insert(TakesKeys);
}

/// Cells a button labelled `label` takes.
fn button_cols(label: &str) -> u16 {
    button_width(&Line::from(label))
}

fn spawn_button(
    commands: &mut Commands,
    which: ConfirmButton,
    label: String,
    foot: Entity,
) -> Entity {
    let width = f32::from(button_cols(&label));
    commands
        .spawn((
            button(label),
            which,
            placed(),
            Node {
                flex_shrink: 0.0,
                ..cols(width)
            },
            ChildOf(foot),
        ))
        .observe(handle_choice)
        .id()
}

/// Runs what the chosen button answers: the work asked about, or nothing.
fn handle_choice(
    activated: On<Activate>,
    buttons: Query<&ConfirmButton>,
    mut confirm: ResMut<Confirm>,
    mut commands: Commands,
) {
    let Ok(which) = buttons.get(activated.entity) else {
        return;
    };
    let Some(asked) = confirm.asked.take() else {
        return;
    };
    if *which == ConfirmButton::Primary {
        commands.queue(asked.then);
    }
}

/// Cancels the question standing, changing nothing.
pub fn cancel_question(_: In<Args>, mut confirm: ResMut<Confirm>) -> Outcome {
    if confirm.asked.is_some() {
        confirm.asked = None;
    }
    Outcome::Done
}

/// Moves the keyboard to the other button, there being two; Enter is the
/// focused button's own.
pub fn switch_answer(
    _: In<Args>,
    mut focus: ResMut<InputFocus>,
    buttons: Query<Entity, With<ConfirmButton>>,
) -> Outcome {
    let focused = focus.get();
    if let Some(other) = buttons.iter().find(|button| Some(*button) != focused) {
        focus.set(other, FocusCause::Navigated);
    }
    Outcome::Done
}

#[cfg(test)]
pub mod tests;

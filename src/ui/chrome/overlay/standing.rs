//! The cycle an overlay runs: take down what stands, take the keyboard,
//! give it back when it closes.

use std::borrow::Cow;

use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entities;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, Entity, EntityEvent, On, Query, ResMut, With};
use bevy_ecs::system::SystemParam;
use bevy_input_focus::InputFocus;
use bevy_input_focus::tab_navigation::TabGroup;
use bevy_ui::{FlexDirection, Node, UiRect, Val};
use plurimus::ratatui_core::symbols::border;
use plurimus::ui::modal::{DismissCause, ModalDismiss, ModalOpen};
use plurimus::ui::stack::GlobalZIndex;
use plurimus::widgets::{Popover, WidgetBorder, pane};

use super::{BORDER, Backdrop, OverlayFocus, PADDING};
use crate::ui::chrome::layout::{Body, filling, placed};

/// Marks the root of an overlay a click outside leaves standing, and every
/// overlay beneath it with it: a question is answered, not walked away from.
#[derive(Component, Debug)]
pub struct Stays;

/// One kind of overlay, spawned as it opens and despawned as it closes.
/// `Marker` is the component its root carries. Taking the keyboard and
/// giving it back are the two ends of one stack, reached only through
/// [`Standing::open`] and [`Standing::close`].
#[derive(SystemParam)]
pub struct Standing<'w, 's, Marker: Component + Default> {
    open: Query<'w, 's, Entity, With<Marker>>,
    body: Query<'w, 's, Entity, With<Body>>,
    focus: ResMut<'w, InputFocus>,
    taken: ResMut<'w, OverlayFocus>,
    entities: &'w Entities,
}

impl<Marker: Component + Default> Standing<'_, '_, Marker> {
    /// Opens the overlay: a root under the body laid out as `placement`,
    /// blanking what it covers, and a box titled `title` filling it, which
    /// is what this answers with for the overlay's widgets to be spawned
    /// in. A click outside closes it. `None` is an overlay already open,
    /// or a shell with no body to hang one under.
    pub fn open(
        &mut self,
        commands: &mut Commands,
        title: Cow<'static, str>,
        placement: impl Bundle,
    ) -> Option<Entity> {
        self.open_parts(commands, title, placement)
            .map(|(_, inside)| inside)
    }

    /// As [`Standing::open`], answering with the root as well as the box,
    /// for an overlay that stands something of its own beside the box.
    pub fn open_parts(
        &mut self,
        commands: &mut Commands,
        title: Cow<'static, str>,
        placement: impl Bundle,
    ) -> Option<(Entity, Entity)> {
        if !self.open.is_empty() {
            return None;
        }
        let body = self.body.single().ok()?;
        let height = self.taken.take::<Marker>(&self.focus);
        let root = commands
            .spawn((
                Marker::default(),
                ModalOpen,
                TabGroup::modal(),
                stacked(height),
                Backdrop,
                Backdrop::widget(),
                placed(),
                placement,
                ChildOf(body),
            ))
            .observe(close_on_dismiss)
            .observe(close_asked::<Marker>)
            .id();
        let inside = commands
            .spawn((
                pane(title),
                WidgetBorder(border::ROUNDED),
                boxed(),
                placed(),
                ChildOf(root),
            ))
            .id();
        Some((root, inside))
    }

    /// What holds the keyboard.
    pub fn focused(&self) -> Option<Entity> {
        self.focus.get()
    }

    /// Takes down what stands and gives the keyboard back.
    pub fn close(&mut self, commands: &mut Commands) {
        for open in &self.open {
            commands.entity(open).despawn();
        }
        self.taken.restore::<Marker>(&mut self.focus, self.entities);
    }
}

/// What an overlay standing `height` high is stacked at: over the word's
/// card, a popover, and over every overlay beneath it. A height of its own,
/// since a tie falls back to entity order, which Bevy recycles.
fn stacked(height: usize) -> GlobalZIndex {
    let height = u8::try_from(height).unwrap_or(u8::MAX);
    GlobalZIndex(Popover::Z.0 + 1 + i32::from(height))
}

/// The box an overlay's widgets stand in, one under another inside its
/// border and the cell kept clear either side of it.
pub(crate) fn boxed() -> Node {
    let border = f32::from(BORDER);
    Node {
        border: UiRect::axes(Val::Em(border), Val::Rem(border)),
        padding: UiRect::horizontal(Val::Em(f32::from(PADDING))),
        flex_direction: FlexDirection::Column,
        ..filling()
    }
}

/// Asks the overlay whose root this names to close, as Esc and a click
/// outside it both do.
#[derive(EntityEvent, Debug)]
pub struct CloseOverlay {
    /// The overlay's root.
    pub entity: Entity,
}

/// Asks the overlay plurimus dismissed to close, unless by a wheel tick
/// outside it, which is a reader scrolling, not leaving.
fn close_on_dismiss(dismissed: On<ModalDismiss>, mut commands: Commands) {
    if dismissed.cause != DismissCause::Wheel {
        commands.trigger(CloseOverlay {
            entity: dismissed.entity,
        });
    }
}

/// Closes the `Marker` overlay, unless an overlay that [`Stays`] stands at
/// or above it.
fn close_asked<Marker: Component + Default>(
    asked: On<CloseOverlay>,
    (heights, staying): (Query<&GlobalZIndex>, Query<&GlobalZIndex, With<Stays>>),
    mut standing: Standing<Marker>,
    mut commands: Commands,
) {
    let Ok(height) = heights.get(asked.entity) else {
        return;
    };
    if staying.iter().any(|kept| kept.0 >= height.0) {
        return;
    }
    standing.close(&mut commands);
}

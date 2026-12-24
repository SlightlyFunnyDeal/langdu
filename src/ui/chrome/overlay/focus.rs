//! The keyboard the overlays took, and who is owed it back.

use std::any::TypeId;

use bevy_ecs::entity::Entities;
use bevy_ecs::prelude::{Component, Entity, Resource};
use bevy_input_focus::{FocusCause, InputFocus};

/// One overlay's place on the stack: which overlay took the keyboard, what
/// held it before, and how high the overlay stands.
#[derive(Debug)]
struct Taken {
    owner: TypeId,
    held: Option<Entity>,
    height: usize,
}

/// What held the keyboard before each standing overlay took it, in the
/// order they took it. Overlays nest - a question asked over a list - so
/// what a close gives back is what the one beneath it had.
#[derive(Resource, Default, Debug)]
pub struct OverlayFocus {
    taken: Vec<Taken>,
}

impl OverlayFocus {
    /// Remembers what holds the keyboard, to be given back when the
    /// `Marker` overlay closes, and answers how high it stands: one over the
    /// topmost, not how many are under it, since one of those may have closed.
    pub fn take<Marker: Component>(&mut self, focus: &InputFocus) -> usize {
        let height = self.taken.last().map_or(0, |below| below.height + 1);
        self.taken.push(Taken {
            owner: TypeId::of::<Marker>(),
            held: focus.get(),
            height,
        });
        height
    }

    /// Takes down the `Marker` overlay's frame. An overlay standing above
    /// it keeps the keyboard and is owed what this one was; with none
    /// above, the keyboard goes back to what held it, or to the reader
    /// where that is gone.
    pub fn restore<Marker: Component>(&mut self, focus: &mut InputFocus, entities: &Entities) {
        let Some(at) = self.frame_of::<Marker>() else {
            return;
        };
        let closed = self.taken.remove(at);
        if let Some(above) = self.taken.get_mut(at) {
            above.held = closed.held;
            return;
        }
        match closed.held.filter(|held| entities.contains(*held)) {
            Some(held) => focus.set(held, FocusCause::Navigated),
            None => focus.clear(),
        }
    }

    fn frame_of<Marker: Component>(&self) -> Option<usize> {
        let owner = TypeId::of::<Marker>();
        self.taken.iter().position(|frame| frame.owner == owner)
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::prelude::World;

    use super::*;

    #[derive(Component)]
    struct Under;

    #[derive(Component)]
    struct Above;

    fn spawned<const N: usize>(world: &mut World) -> [Entity; N] {
        [(); N].map(|()| world.spawn_empty().id())
    }

    #[test]
    fn overlays_give_the_keyboard_back_in_the_order_they_took_it() {
        let mut world = World::new();
        let [view, field] = spawned(&mut world);
        let mut stack = OverlayFocus::default();
        let mut focus = InputFocus::from_entity(view);
        assert_eq!(stack.take::<Under>(&focus), 0);
        focus.set(field, FocusCause::Navigated);
        assert_eq!(stack.take::<Above>(&focus), 1);

        stack.restore::<Above>(&mut focus, world.entities());
        assert_eq!(focus.get(), Some(field));
        stack.restore::<Under>(&mut focus, world.entities());
        assert_eq!(focus.get(), Some(view));
        assert_eq!(stack.take::<Under>(&focus), 0, "its frame is gone");
    }

    #[test]
    fn an_overlay_closing_beneath_another_passes_what_it_was_owed_up() {
        let mut world = World::new();
        let [view, field, button] = spawned(&mut world);
        let mut stack = OverlayFocus::default();
        let mut focus = InputFocus::from_entity(view);
        stack.take::<Under>(&focus);
        focus.set(field, FocusCause::Navigated);
        stack.take::<Above>(&focus);
        focus.set(button, FocusCause::Navigated);

        stack.restore::<Under>(&mut focus, world.entities());
        assert_eq!(focus.get(), Some(button), "the one above still holds it");
        stack.restore::<Above>(&mut focus, world.entities());
        assert_eq!(
            focus.get(),
            Some(view),
            "and is owed what the closed one was"
        );
    }

    #[test]
    fn a_holder_that_is_gone_is_not_given_the_keyboard() {
        let mut world = World::new();
        let [view, button] = spawned(&mut world);
        let mut stack = OverlayFocus::default();
        let mut focus = InputFocus::from_entity(view);
        stack.take::<Under>(&focus);
        focus.set(button, FocusCause::Navigated);
        world.despawn(view);

        stack.restore::<Under>(&mut focus, world.entities());
        assert_eq!(focus.get(), None);
    }

    #[test]
    fn closing_what_does_not_stand_leaves_the_keyboard() {
        let mut world = World::new();
        let [view] = spawned(&mut world);
        let mut stack = OverlayFocus::default();
        let mut focus = InputFocus::from_entity(view);

        stack.restore::<Under>(&mut focus, world.entities());
        assert_eq!(focus.get(), Some(view));
    }
}

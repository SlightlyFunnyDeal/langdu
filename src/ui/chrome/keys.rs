//! What the keys do, in this terminal's spelling.
//!
//! The bindings themselves are shared; what is here is who holds the
//! keyboard, and the translation of a shared key into the one the terminal
//! framework reads.

use crate::common::command::repeats;
use crate::common::keymap::Keymap;
pub use crate::common::keys::Holder;
use crate::common::keys::{Binding, Held};
use bevy_derive::Deref;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{
    Added, Commands, Component, Entity, MessageReader, Query, Res, ResMut, Resource, With,
};
use bevy_ecs::system::SystemParam;
use bevy_input::keyboard::KeyboardInput;
use bevy_input_focus::{FocusCause, InputFocus};
use plurimus::input::HeldModifiers;
use plurimus::text::TextInput;
use plurimus::ui::keys::{Key, KeyBinding, first_bound};

use crate::ui::chrome::command::registry::Registry;

/// What a widget means by holding the keyboard, carried by the entity that
/// takes the focus or by one it descends from.
///
/// Declared by the widget rather than looked up by kind, so a box added to
/// the shell says what its keys mean where it is spawned instead of being
/// enumerated here; a box says it once for every part under it.
#[derive(Component, Debug, Clone, Copy)]
pub struct HoldsKeys(pub Holder);

/// Marks a widget that takes the keyboard the frame after it appears.
///
/// A frame later rather than where it is spawned: a key runs its command
/// before focus dispatch, so a box focused there would be handed the very
/// press that asked for it. One system rather than one per box, since the
/// deferral is the whole of what they share.
#[derive(Component, Debug)]
pub struct TakesKeys;

/// Gives a newly spawned box the keyboard.
pub fn take_keys(spawned: Query<Entity, Added<TakesKeys>>, mut focus: ResMut<InputFocus>) {
    if let Some(taking) = spawned.iter().next() {
        focus.set(taking, FocusCause::Navigated);
    }
}

/// What each widget means by holding the keyboard.
///
/// Focus rests on a virtual window until a widget takes it, so this asks
/// what the focused entity, or the nearest entity it descends from,
/// declares rather than whether anything is focused.
#[derive(SystemParam)]
pub struct Holders<'w, 's> {
    holders: Query<'w, 's, &'static HoldsKeys>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl Holders<'_, '_> {
    /// What holding the keyboard means while `focused` has it.
    pub fn of(&self, focused: Option<Entity>) -> Holder {
        let Some(focused) = focused else {
            return Holder::Reader;
        };
        std::iter::once(focused)
            .chain(self.parents.iter_ancestors(focused))
            .find_map(|entity| self.holders.get(entity).ok())
            .map_or(Holder::Reader, |holds| holds.0)
    }
}

/// Which of them holds it.
#[derive(SystemParam)]
pub struct Keyboard<'w, 's> {
    focus: Res<'w, InputFocus>,
    holders: Holders<'w, 's>,
}

impl Keyboard<'_, '_> {
    /// Whether what holds the keyboard changed this frame.
    pub fn is_changed(&self) -> bool {
        self.focus.is_changed()
    }

    /// What holds it.
    pub fn holder(&self) -> Holder {
        self.holders.of(self.focus.get())
    }
}

/// The keys in force this session: the table, under what the settings
/// file's `[keys]` gave in its place. What fires, what a hint names and
/// what the help lists are all read from here.
#[derive(Resource, Debug, Default, Deref)]
pub struct Keys(pub Keymap);

/// Whether `binding` is a key a typed field types: a character pressed
/// alone.
const fn is_typed(binding: &Binding) -> bool {
    matches!(binding.key, crate::common::keys::Key::Character(_))
        && matches!(binding.held, Held::Bare)
}

/// One shared binding as this framework spells it.
#[must_use]
pub fn keyed(binding: &Binding) -> KeyBinding {
    let key = framework_key(binding.key);
    match binding.held {
        Held::Bare => KeyBinding::new(key),
        Held::Ctrl => KeyBinding::new(key).with_ctrl(),
        Held::Alt => KeyBinding::new(key).with_alt(),
        Held::Shift => KeyBinding::new(key).with_shift(),
    }
}

/// A shared key as this framework spells it.
#[must_use]
pub fn framework_key(key: crate::common::keys::Key) -> Key {
    match key {
        crate::common::keys::Key::Character(character) => Key::Character(character.into()),
        crate::common::keys::Key::Enter => Key::Enter,
        crate::common::keys::Key::Tab => Key::Tab,
        crate::common::keys::Key::Escape => Key::Escape,
        crate::common::keys::Key::ArrowUp => Key::ArrowUp,
        crate::common::keys::Key::ArrowDown => Key::ArrowDown,
        crate::common::keys::Key::ArrowLeft => Key::ArrowLeft,
        crate::common::keys::Key::ArrowRight => Key::ArrowRight,
        crate::common::keys::Key::PageUp => Key::PageUp,
        crate::common::keys::Key::PageDown => Key::PageDown,
        crate::common::keys::Key::Home => Key::Home,
        crate::common::keys::Key::End => Key::End,
        crate::common::keys::Key::F1 => Key::F1,
    }
}

/// Runs what this frame's key presses ask for.
///
/// Runs before focus dispatch, so a command chord is decided before the
/// focused editor sees the press: the box it closes is given no chance to
/// act on the key that closed it. A bare character is the field's while a
/// typed field holds the keyboard - part of what is typed, never a
/// command - so only the keys a field does not type reach a binding there.
pub fn read_keys(
    mut keys: MessageReader<KeyboardInput>,
    held: HeldModifiers,
    (keyboard, keymap, typing): (Keyboard, Res<Keys>, Query<(), With<TextInput>>),
    registry: Res<Registry>,
    mut commands: Commands,
) {
    if keys.is_empty() {
        return;
    }
    // Scanned over what this holder can be asked: two bindings may share a
    // key, and matching on the key alone leaves the second unreachable.
    let holder = keyboard.holder();
    let is_typing = (keyboard.focus.get()).is_some_and(|focused| typing.contains(focused));
    let reachable: Vec<(KeyBinding, &'static str)> = keymap
        .bindings()
        .iter()
        .filter(|binding| binding.when.allows(holder))
        .filter(|binding| !(is_typing && is_typed(binding)))
        .map(|binding| (keyed(binding), binding.line))
        .collect();
    let held = held.get();
    for input in keys.read() {
        let line = first_bound(&reachable, input, held);
        // A key held down acts again only where its command says it may.
        if let Some(line) = line.filter(|line| !input.repeat || repeats(line)) {
            registry.run_line(&mut commands, line);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_input::keyboard::Key;
    use bevy_input_focus::InputFocus;

    use super::Holder;
    use crate::ui::test_harness::{
        has_quit, headless_app, hold_key, holder, open_overlay, open_paste, read_text, settle,
    };
    use plurimus::input::KeyModifiers;
    use plurimus::testing::press_key_with;
    use plurimus::testing::{character, press_key};

    /// An arrow is always its holder's: the reader's moves the reading's
    /// focus, the palette's moves its caret or suggestion, and the list's
    /// moves its cursor - none of them hands the keyboard to another widget.
    #[test]
    fn an_arrow_never_moves_the_keyboard() {
        let arrows = [
            Key::ArrowDown,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowLeft,
        ];
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。你好世界。");
        for (opening, holding) in [
            (None, Holder::Reader),
            (Some(Key::F1), Holder::Palette),
            (Some(character('t')), Holder::Contents),
        ] {
            if let Some(key) = opening {
                press_key(&mut app, Key::Escape);
                press_key(&mut app, key);
                settle(&mut app);
            }
            assert_eq!(holder(&mut app), holding, "it opened without the keyboard");
            for arrow in &arrows {
                press_key(&mut app, arrow.clone());
                assert_eq!(
                    holder(&mut app),
                    holding,
                    "{arrow:?} moved it from {holding:?}"
                );
            }
        }
    }

    /// Tab moves between fields and nothing else: on the page, in the
    /// contents and over the jobs it neither moves the keyboard nor opens
    /// anything.
    #[test]
    fn tab_moves_nothing_outside_a_form() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。你好世界。");
        for (opening, holding) in [
            (vec![], Holder::Reader),
            (vec![character('t')], Holder::Contents),
            (
                vec![Key::Escape, character(','), character(']')],
                Holder::Jobs,
            ),
        ] {
            for key in opening {
                press_key(&mut app, key);
                settle(&mut app);
            }
            let focus = app.world().resource::<InputFocus>().get();
            press_key(&mut app, Key::Tab);
            settle(&mut app);
            assert_eq!(holder(&mut app), holding, "Tab moved it from {holding:?}");
            assert_eq!(app.world().resource::<InputFocus>().get(), focus);
        }
    }

    /// A toggle held down acts once: repeating, `t` would close the list it
    /// had just opened.
    #[test]
    fn a_held_toggle_acts_once() {
        let mut app = headless_app();
        read_text(&mut app, "今天天氣很好。你好世界。");

        hold_key(&mut app, character('t'), 3);
        settle(&mut app);

        assert_eq!(holder(&mut app), Holder::Contents);
    }

    /// `q` quits from the page, and Ctrl-C from anywhere, a box included.
    #[test]
    fn q_and_ctrl_c_quit() {
        for (from_a_box, key, chord) in [(false, 'q', false), (false, 'c', true), (true, 'c', true)]
        {
            let mut app = headless_app();
            if from_a_box {
                open_overlay(&mut app);
                assert_eq!(holder(&mut app), Holder::Choosing);
            }
            if chord {
                press_key_with(
                    &mut app,
                    character(key),
                    KeyModifiers::none().with_ctrl(true),
                );
            } else {
                press_key(&mut app, character(key));
            }
            assert!(has_quit(&app), "from a box: {from_a_box}, then {key}");
        }
    }

    /// The gate reads what the focused entity declares, so a box added to
    /// the shell says what its keys mean where it is spawned rather than
    /// being enumerated in the gate.
    #[test]
    fn what_holds_the_keyboard_is_what_the_focused_widget_says() {
        let mut app = headless_app();
        assert_eq!(holder(&mut app), Holder::Reader);

        open_paste(&mut app);
        assert_eq!(holder(&mut app), Holder::Import);

        press_key(&mut app, Key::Tab);
        press_key(&mut app, Key::F1);
        assert_eq!(holder(&mut app), Holder::Palette);
    }

    #[test]
    fn an_unbound_key_does_nothing() {
        let mut app = headless_app();
        press_key(&mut app, character('z'));

        assert!(!has_quit(&app));
    }
}

//! The box a dictionary is imported in, over the list: a name to call it,
//! left empty for the one its files give, and a picker its files are chosen
//! in. Choosing one starts the import in the jobs and closes the box.

use std::path::{Path, PathBuf};

use crate::client::files;
use crate::client::shelf::refuse_listed;
use crate::common::command::{Args, Outcome};
use crate::dictionary::is_dictionary_file;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query, Res, ResMut, Resource, With};
use bevy_ecs::system::{In, SystemParam};
use bevy_input::keyboard::KeyboardInput;
use bevy_input_focus::{FocusCause, FocusedInput, InputFocus};
use plurimus::input::HeldModifiers;
use plurimus::text::TextInput;
use plurimus::ui::ValueChange;
use rust_i18n::t;

use crate::ui::book::dictionary::{ImportingDictionary, start_dictionary_import};
use crate::ui::chrome::form::{
    FORM_COLS, FORM_ROWS, picker, placeholder, spawn_labelled_field, started_in, tab_step,
};
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::{growing, placed};
use crate::ui::chrome::overlay::{Standing, centred};
use crate::ui::chrome::theme::Theme;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::Tasks;
use crate::ui::settings::Preferences;

/// The box's root.
#[derive(Component, Debug, Default)]
pub struct ImportRoot;

/// The field a dictionary's name is typed into.
#[derive(Component, Debug)]
pub struct ImportName;

/// The picker its files are chosen in.
#[derive(Component, Debug)]
pub struct ImportPicker;

/// Where the last dictionary was picked from this session, which the
/// picker opens on again.
#[derive(Resource, Debug, Default)]
pub struct PickedFrom(Option<PathBuf>);

/// Whether `path` names a file a dictionary is imported by.
fn is_dictionary(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| is_dictionary_file(&name.to_string_lossy()))
}

/// Opens the box over whatever holds the keyboard, or in a page the browser's
/// own chooser, whose files are then imported with no box.
pub fn open_import(
    _: In<Args>,
    mut standing: Standing<ImportRoot>,
    (from, theme): (Res<PickedFrom>, Res<Theme>),
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) -> Outcome {
    if files::choose_dictionary() {
        toasts.say(t!("dictionary-import.choose"));
        return Outcome::Done;
    }
    let placement = centred(FORM_COLS, FORM_ROWS);
    let title = t!("dictionary-import.title");
    let Some(inside) = standing.open(&mut commands, title, placement) else {
        return Outcome::Done;
    };
    commands
        .entity(inside)
        .insert(HoldsKeys(Holder::DictionaryImport))
        .observe(switch_part);
    spawn_labelled_field(&mut commands, inside, &t!("dictionary-import.name"))
        .insert((ImportName, placeholder(&t!("dictionary-import.name.hint"))));
    let start = from.0.clone().unwrap_or_else(started_in);
    commands
        .spawn((
            ImportPicker,
            picker(start, &theme, is_dictionary),
            TakesKeys,
            placed(),
            growing(),
            ChildOf(inside),
        ))
        .observe(import_picked);
    Outcome::Done
}

/// Moves the keyboard between the name and the picker on Tab, either way.
fn switch_part(
    mut pressed: On<FocusedInput<KeyboardInput>>,
    held: HeldModifiers,
    names: Query<Entity, With<ImportName>>,
    pickers: Query<Entity, With<ImportPicker>>,
    mut focus: ResMut<InputFocus>,
) {
    if tab_step(&mut pressed, &held).is_none() {
        return;
    }
    let is_naming = names.iter().any(|name| focus.get() == Some(name));
    let next = if is_naming {
        pickers.iter().next()
    } else {
        names.iter().next()
    };
    if let Some(next) = next {
        focus.set(next, FocusCause::Navigated);
    }
}

/// What choosing a file reaches.
#[derive(SystemParam)]
pub struct Importing<'w, 's> {
    names: Query<'w, 's, &'static TextInput, With<ImportName>>,
    running: Option<Res<'w, ImportingDictionary>>,
    standing: Standing<'w, 's, ImportRoot>,
    preferences: Res<'w, Preferences>,
    tasks: ResMut<'w, Tasks>,
    from: ResMut<'w, PickedFrom>,
    toasts: ResMut<'w, Toasts>,
    commands: Commands<'w, 's>,
}

impl Importing<'_, '_> {
    /// The name typed, if one was.
    fn name(&self) -> Option<String> {
        self.names
            .iter()
            .next()
            .map(|field| field.value().trim().to_owned())
            .filter(|name| !name.is_empty())
    }

    /// Why `name` cannot be imported now, if it cannot: one import runs at
    /// a time, and a name on the list is taken. A dictionary's own name is
    /// only known once it is compiled, and is checked then.
    fn refusal(&self, name: Option<&str>) -> Option<String> {
        if self.running.is_some() {
            return Some(t!("dictionary-import.already").into_owned());
        }
        let listed = &self.preferences.settings().dictionaries;
        refuse_listed(listed, name?).err()
    }

    /// Starts importing the dictionary the files `picked` belong to and closes
    /// the box, or says why not and leaves it standing.
    fn begin(&mut self, picked: Vec<PathBuf>) {
        let name = self.name();
        if let Some(why) = self.refusal(name.as_deref()) {
            self.toasts.warn(why);
            return;
        }
        self.from.0 = (picked.first())
            .and_then(|file| file.parent())
            .map(Path::to_owned);
        let dir = self.preferences.dictionaries_dir().to_owned();
        let commands = &mut self.commands;
        match start_dictionary_import(picked, name, dir, &mut self.tasks, commands) {
            Ok(()) => self.standing.close(commands),
            Err(why) => self.toasts.warn(why),
        }
    }
}

/// Imports the dictionary the file chosen in the box's picker belongs to.
fn import_picked(chosen: On<ValueChange<PathBuf>>, mut importing: Importing) {
    importing.begin(vec![chosen.value.clone()]);
}

/// Imports the dictionary `files` hold, chosen in the browser's own chooser.
#[cfg(any(target_arch = "wasm32", test))]
pub fn import_chosen(In(files): In<Vec<PathBuf>>, mut importing: Importing) {
    importing.begin(files);
}

#[cfg(test)]
mod tests;

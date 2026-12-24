//! What the form's keys do: move between rows, pick among a row's
//! choices, tick a box, and keep what is typed.

use crate::client::paths::as_written;
use crate::client::settings::{CardReading, FaceName, Language, Setting, Settings, ThemeName};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Entity, On, Query, ResMut, With};
use bevy_ecs::system::{In, SystemParam};
use bevy_input_focus::{FocusCause, InputFocus};
use plurimus::bevy_picking::events::PointerClick;
use plurimus::bevy_picking::pointer::PointerButton;
use plurimus::text::{Submit, TextInput};
use rust_i18n::t;

use super::picker::OpenVoices;
use super::rows::{Choice, StepArrow};
use super::{Field, Form, SettingsForm};
use crate::common::command::{Args, Outcome};
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::queueing::AutoQueue;
use crate::ui::settings::Preferences;

/// What changing a setting reaches: the settings and their file, what
/// the reader is told, the one setting a running session follows, and the
/// picker the voice is changed in.
#[derive(SystemParam)]
pub struct Changing<'w> {
    preferences: ResMut<'w, Preferences>,
    toasts: ResMut<'w, Toasts>,
    auto_queue: ResMut<'w, AutoQueue>,
    open_voices: MessageWriter<'w, OpenVoices>,
}

impl Changing<'_> {
    fn settings(&self) -> &Settings {
        self.preferences.settings()
    }

    /// The preferences changes are written to.
    pub(super) fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// Takes `setting` for `field` and keeps it, saying when it takes
    /// effect only at the next start, or why it was not kept.
    fn change(&mut self, field: Field, setting: &Setting) {
        if let Err(why) = self.preferences.change(setting) {
            self.toasts.warn(why);
        }
        if let Setting::AutoQueue(is_on) = setting {
            *self.auto_queue = AutoQueue::new(*is_on);
        }
        if field.is_read_at_start() {
            self.toasts.say(t!("settings.next-start"));
        }
    }

    /// Keeps what was typed into each of `typed`'s rows, as leaving the row
    /// does: on closing the overlay, and on leaving its Settings tab.
    pub(super) fn commit_typed(&mut self, typed: &Query<(&Field, &TextInput)>) {
        for (field, input) in typed {
            self.commit(*field, input.value());
        }
    }

    /// Keeps what was typed into `field`, if it says something new.
    pub(super) fn commit(&mut self, field: Field, typed: &str) {
        if typed == typed_value(self.settings(), field) {
            return;
        }
        let typed = typed.to_owned();
        let setting = match field {
            Field::Models => Setting::Models(typed),
            Field::Dictionary => Setting::Dictionary(typed),
            Field::Translator => Setting::Translator(typed),
            _ => return,
        };
        self.change(field, &setting);
    }
}

/// What a typed row shows: what is set, or for the models the voice's own
/// folder, which leaving the row unchanged does not write.
pub fn typed_value(settings: &Settings, field: Field) -> String {
    match field {
        Field::Models => settings.models.as_ref().map_or_else(
            || settings.voice.default_models().to_owned(),
            |models| as_written(models).display().to_string(),
        ),
        Field::Translator => as_written(&settings.translator).display().to_string(),
        Field::Dictionary => (settings.dictionary.as_ref())
            .map(|dictionary| as_written(dictionary).display().to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// Which choice of `field` is set, for a row picked from a few.
pub fn chosen(settings: &Settings, field: Field) -> usize {
    let position = match field {
        Field::Language => Language::ALL.iter().position(|it| *it == settings.language),
        Field::Theme => ThemeName::ALL.iter().position(|it| *it == settings.theme),
        Field::Face => FaceName::ALL.iter().position(|it| *it == settings.face),
        Field::CardReading => CardReading::ALL
            .iter()
            .position(|it| *it == settings.card_reading),
        _ => None,
    };
    position.unwrap_or(0)
}

/// The setting the `at`th choice of `field` is.
pub(super) fn choice(field: Field, at: usize) -> Option<Setting> {
    match field {
        Field::Language => Language::ALL.get(at).copied().map(Setting::Language),
        Field::Theme => ThemeName::ALL.get(at).copied().map(Setting::Theme),
        Field::Face => FaceName::ALL.get(at).copied().map(Setting::Face),
        Field::CardReading => CardReading::ALL.get(at).copied().map(Setting::CardReading),
        _ => None,
    }
}

/// What moving between rows reaches: where the form is, and the keyboard,
/// which a typed row is handed and the form takes back.
#[derive(SystemParam)]
pub struct Moving<'w, 's> {
    form: ResMut<'w, Form>,
    focus: ResMut<'w, InputFocus>,
    typed: Query<'w, 's, (Entity, &'static Field, &'static TextInput)>,
    roots: Query<'w, 's, Entity, With<SettingsForm>>,
}

impl Moving<'_, '_> {
    /// What was typed into the row the form is on, if it is typed.
    fn typed_here(&self) -> Option<String> {
        self.typed
            .iter()
            .find(|(_, field, _)| **field == self.form.at)
            .map(|(_, _, input)| input.value().to_owned())
    }

    /// Goes to the row `at`, keeping what was typed into the row left.
    fn go(&mut self, at: Field, changing: &mut Changing) {
        if let Some(typed) = self.typed_here() {
            changing.commit(self.form.at, &typed);
        }
        self.form.at = at;
        self.hand_keyboard();
    }

    /// Hands the keyboard to the row's field if it is typed into, and to
    /// the form if not.
    fn hand_keyboard(&mut self) {
        let holder = self
            .typed
            .iter()
            .find(|(_, field, _)| **field == self.form.at)
            .map(|(entity, _, _)| entity)
            .or_else(|| self.roots.iter().next());
        if let Some(holder) = holder {
            self.focus.set(holder, FocusCause::Navigated);
        }
    }
}

/// What a key asks of the form: where it is, what it changes, and whether
/// it stands, a command typed elsewhere having no row to act on.
#[derive(SystemParam)]
pub struct Asking<'w, 's> {
    moving: Moving<'w, 's>,
    changing: Changing<'w>,
}

impl Asking<'_, '_> {
    /// The row the form is on, while the form stands.
    fn field(&self) -> Option<Field> {
        (!self.moving.roots.is_empty()).then_some(self.moving.form.at)
    }

    /// Goes to the row `by` rows on, keeping what was typed into this one.
    ///
    /// Run before focus dispatch, so the keyboard moves to the next row
    /// before the arrow that moved it is delivered: a text field ignores
    /// ↑↓, and the form itself is handed nothing.
    fn go(&mut self, by: isize) -> Outcome {
        if let Some(field) = self.field() {
            let is_windowed = self.changing.preferences.is_windowed();
            self.moving
                .go(field.moved(by, is_windowed), &mut self.changing);
        }
        Outcome::Done
    }

    /// Takes the choice `by` choices on, wrapping round, for a row picked
    /// from a few, or steps the speed that way, held at either end.
    fn choose(&mut self, by: isize) -> Outcome {
        let Some(field) = self.field() else {
            return Outcome::Done;
        };
        if field == Field::Speed {
            step_speed(&mut self.changing, by > 0);
            return Outcome::Done;
        }
        if let Some(count) = field.choices() {
            let at = (chosen(self.changing.settings(), field) + count).saturating_add_signed(by);
            pick(&mut self.changing, field, at % count);
        }
        Outcome::Done
    }
}

/// Goes to the next row.
pub fn next_row(_: In<Args>, mut asking: Asking) -> Outcome {
    asking.go(1)
}

/// Goes to the row before.
pub fn previous_row(_: In<Args>, mut asking: Asking) -> Outcome {
    asking.go(-1)
}

/// Takes the row's next choice.
pub fn next_choice(_: In<Args>, mut asking: Asking) -> Outcome {
    asking.choose(1)
}

/// Takes the row's choice before.
pub fn previous_choice(_: In<Args>, mut asking: Asking) -> Outcome {
    asking.choose(-1)
}

/// Ticks or clears the row's box, or opens the voice's picker.
pub fn toggle_box(_: In<Args>, mut asking: Asking) -> Outcome {
    if let Some(field) = asking.field() {
        toggle(&mut asking.changing, field);
    }
    Outcome::Done
}

/// Takes the `at`th choice of `field`.
fn pick(changing: &mut Changing, field: Field, at: usize) {
    if let Some(setting) = choice(field, at) {
        changing.change(field, &setting);
    }
}

/// Goes to the row clicked and acts on it as its key would: a choice is
/// taken, a box ticked or cleared, and a typed row handed the keyboard.
pub fn handle_form_click(
    click: On<PointerClick>,
    (fields, choices): (Query<&Field>, Query<(&Choice, &ChildOf)>),
    mut moving: Moving,
    mut changing: Changing,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let (owner, choice) = match choices.get(click.entity) {
        Ok((choice, group)) => (group.parent(), Some(choice.0)),
        Err(_) => (click.entity, None),
    };
    let Ok(field) = fields.get(owner).copied() else {
        return;
    };
    if field == moving.form.at {
        moving.hand_keyboard();
    } else {
        moving.go(field, &mut changing);
    }
    match choice {
        Some(at) => pick(&mut changing, field, at),
        None => toggle(&mut changing, field),
    }
}

/// Steps the speed one step faster or slower, where there is a step that
/// way.
fn step_speed(changing: &mut Changing, is_faster: bool) {
    if let Some(stepped) = changing.settings().speed.stepped(is_faster) {
        changing.change(Field::Speed, &Setting::Speed(stepped));
    }
}

/// Goes to the speed's row and steps it the way the arrow clicked points.
pub fn handle_step_click(
    click: On<PointerClick>,
    arrows: Query<&StepArrow>,
    mut moving: Moving,
    mut changing: Changing,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let Ok(arrow) = arrows.get(click.entity) else {
        return;
    };
    moving.go(Field::Speed, &mut changing);
    step_speed(&mut changing, arrow.is_faster);
}

/// Ticks or clears the box `field` is, if it is one, or opens the picker
/// from the voice's row.
fn toggle(changing: &mut Changing, field: Field) {
    let setting = match field {
        Field::Voice => {
            changing.open_voices.write(OpenVoices);
            return;
        }
        Field::Cpu => Setting::Cpu(!changing.settings().cpu),
        Field::AutoQueue => Setting::AutoQueue(!changing.auto_queue.is_on()),
        Field::AutoTranslate => Setting::AutoTranslate(!changing.settings().auto_translate),
        Field::Touch => Setting::Touch(!changing.settings().touch),
        Field::Pictures => Setting::Pictures(!changing.settings().pictures),
        Field::PicturePause => Setting::PicturePause(!changing.settings().picture_pause),
        Field::Tones => Setting::Tones(!changing.settings().tones),
        Field::Pinyin => Setting::Pinyin(!changing.settings().pinyin),
        _ => return,
    };
    changing.change(field, &setting);
}

/// Keeps what was typed into a field when Enter is pressed in it.
pub fn commit_typed(submitted: On<Submit>, fields: Query<&Field>, mut changing: Changing) {
    if let Ok(field) = fields.get(submitted.entity) {
        changing.commit(*field, &submitted.value);
    }
}

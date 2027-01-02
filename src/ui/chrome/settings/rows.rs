//! The form's rows: spawned as the overlay opens, and redrawn whenever a
//! setting, the row picked, the theme or the language moves.

use std::borrow::Cow;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Added, Bundle, Commands, Component, Entity, Has, Mut, Query, Res, With};
use bevy_ecs::system::SystemParam;
use bevy_ui::{FlexDirection, Node};
use plurimus::ratatui_core::style::Modifier;
use plurimus::ratatui_core::text::{Line, Span};
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::text::text_field;
use plurimus::ui::style::UiLabel;
use plurimus::ui::{Checked, Hovered, PressFocusDisabled};
use plurimus::widget::UiWidget;
use plurimus::widgets::{Checkbox, RadioGroup, checkbox, radio};
use rust_i18n::t;

use super::form::{chosen, commit_typed, handle_form_click, typed_value};
use super::labels::{box_label, choice_label, heading_of, label_of};
use super::scroll::{FormLine, spawn_more_below};
use super::stepped::{set_width, spawn_stepper};
use super::{Field, Form, Group, SettingsForm, overlay_cols};
use crate::client::settings::Settings;
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::{BodyRect, CURSOR, cols, filling, growing, placed, rows};
use crate::ui::chrome::overlay::{BORDER, PADDING};
use crate::ui::chrome::theme::Look;
use crate::ui::queue::queueing::AutoQueue;
use crate::ui::settings::{Preferences, Screen};
use crate::ui::text::{clipped_end, clipped_middle, display_width, padded};

/// The cells a row's label takes, its mark and the gap after it included:
/// wide enough for the longest in either language.
pub(super) const LABEL_CELLS: u16 = 16;

/// What stands in for the cursor's mark on the rows the form is not on.
const UNPICKED: &str = "  ";

/// The cells a radio's mark or a box's takes, before its label.
const MARK_CELLS: u16 = 4;

/// The cells kept clear after a radio's label.
pub(super) const RADIO_GAP: u16 = 2;

/// The cells a radio saying `said` takes, the gap after it included.
pub(super) fn radio_cells(said: &str) -> u16 {
    MARK_CELLS + display_width(said) + RADIO_GAP
}

/// The label at the head of a row.
#[derive(Debug, Component)]
pub struct FieldLabel;

/// Which of its row's choices a radio is.
#[derive(Debug, Clone, Copy, Component)]
pub struct Choice(pub usize);

/// The voice and speaker reading, a click or a key away from the picker.
#[derive(Debug, Component)]
pub struct VoiceShown;

/// What follows the voice on its row, saying it opens something.
const OPENS: &str = " ›";

/// A line of the form that says something rather than sets it.
#[derive(Debug, Clone, Copy, Component)]
pub enum Note {
    /// The heading over a group's rows.
    Heading(Group),
    /// Where the keys are rebound, under the rows.
    Keys,
}

/// Spawns the form under `inside`, its typed rows holding what
/// `preferences` sets.
///
/// A press inside it moves no focus, the form handing the keyboard out
/// itself; the box and the typed fields, which take focus whatever is
/// above them, hold it as the form's by being under it.
pub(super) fn spawn_settings(commands: &mut Commands, inside: Entity, preferences: &Preferences) {
    let root = commands
        .spawn((
            SettingsForm,
            HoldsKeys(Holder::Settings),
            TakesKeys,
            PressFocusDisabled,
            // Drawn as nothing; it gives the form the area it scrolls in.
            UiWidget::default(),
            Node {
                flex_direction: FlexDirection::Column,
                ..filling()
            },
            ChildOf(inside),
        ))
        .id();
    for (at, line) in lines(preferences.screen()).into_iter().enumerate() {
        let field = match line {
            FormPart::Field(field) => Some(field),
            FormPart::Note(_) => None,
        };
        let row = spawn_row(commands, root, FormLine { at, field });
        match line {
            FormPart::Note(note) => spawn_drawn(commands, row, note),
            FormPart::Field(field) => spawn_field(commands, row, field, preferences),
        }
    }
    spawn_more_below(commands, root);
}

/// What one of the form's lines is.
#[derive(Debug, Clone, Copy)]
enum FormPart {
    Field(Field),
    Note(Note),
}

/// The form's lines, top to bottom: each group's heading before its rows,
/// then the keys' note.
fn lines(screen: Screen) -> Vec<FormPart> {
    let mut lines = Vec::new();
    let mut group = None;
    for field in Field::shown(screen) {
        if group != Some(field.group()) {
            group = Some(field.group());
            lines.push(FormPart::Note(Note::Heading(field.group())));
        }
        lines.push(FormPart::Field(field));
    }
    if screen != Screen::Page {
        lines.push(FormPart::Note(Note::Keys));
    }
    lines
}

/// A line that is drawn and sets nothing.
fn spawn_drawn(commands: &mut Commands, row: Entity, part: impl Bundle) {
    commands.spawn((part, UiWidget::default(), placed(), growing(), ChildOf(row)));
}

/// A row's label and what sets it.
fn spawn_field(commands: &mut Commands, row: Entity, field: Field, preferences: &Preferences) {
    commands
        .spawn((
            FieldLabel,
            field,
            UiWidget::default(),
            Hovered::default(),
            placed(),
            cols(f32::from(LABEL_CELLS)),
            ChildOf(row),
        ))
        .observe(handle_form_click);
    spawn_setter(commands, row, field, preferences);
}

fn spawn_row(commands: &mut Commands, root: Entity, line: FormLine) -> Entity {
    commands
        .spawn((
            line,
            Node {
                flex_direction: FlexDirection::Row,
                ..rows(1.0)
            },
            ChildOf(root),
        ))
        .id()
}

/// What sets `field`: a radio per choice, and the choice set between two
/// arrows for a form too narrow for them; a box; or a text field.
fn spawn_setter(commands: &mut Commands, row: Entity, field: Field, preferences: &Preferences) {
    if let Some(count) = field.choices() {
        spawn_radios(commands, row, field, count);
        spawn_stepper(commands, row, field);
        return;
    }
    if field == Field::Speed {
        spawn_stepper(commands, row, field);
        return;
    }
    if field == Field::Voice {
        commands
            .spawn((
                VoiceShown,
                field,
                UiWidget::default(),
                Hovered::default(),
                placed(),
                growing(),
                ChildOf(row),
            ))
            .observe(handle_form_click);
        return;
    }
    if field.is_typed() {
        let typed = typed_value(preferences.settings(), field);
        commands
            .spawn((text_field(typed), field, placed(), growing(), ChildOf(row)))
            .observe(commit_typed)
            .observe(handle_form_click);
        return;
    }
    commands
        .spawn((checkbox(""), field, placed(), growing(), ChildOf(row)))
        .observe(handle_form_click);
}

/// A radio for each of `field`'s `count` choices, side by side.
fn spawn_radios(commands: &mut Commands, row: Entity, field: Field, count: usize) {
    let group = commands
        .spawn((
            RadioGroup,
            field,
            UiWidget::default(),
            placed(),
            Node {
                flex_direction: FlexDirection::Row,
                ..growing()
            },
            ChildOf(row),
        ))
        .id();
    for at in 0..count {
        commands
            .spawn((radio(""), Choice(at), placed(), cols(0.0), ChildOf(group)))
            .observe(handle_form_click);
    }
}

/// What decides how the rows are drawn.
#[derive(SystemParam)]
pub struct Shown<'w, 's> {
    preferences: Res<'w, Preferences>,
    form: Res<'w, Form>,
    auto_queue: Res<'w, AutoQueue>,
    look: Look<'w>,
    body: Res<'w, BodyRect>,
    opened: Query<'w, 's, (), Added<SettingsForm>>,
}

impl Shown<'_, '_> {
    fn is_changed(&self) -> bool {
        self.form.is_changed() || self.is_restated()
    }

    pub(super) fn settings(&self) -> &Settings {
        self.preferences.settings()
    }

    pub(super) fn screen(&self) -> Screen {
        self.preferences.screen()
    }

    /// How wide a row is: the overlay inside its border and padding.
    pub(super) fn room(&self) -> u16 {
        overlay_cols(*self.body).saturating_sub(2 * (BORDER + PADDING))
    }

    /// Whether every setter is to be drawn again, the form having just
    /// opened, or what it shows or its width having moved.
    pub(super) fn is_restated(&self) -> bool {
        !self.opened.is_empty()
            || self.preferences.is_changed()
            || self.auto_queue.is_changed()
            || self.look.is_changed()
            || self.body.is_changed()
    }

    /// Whether `field`'s box is ticked.
    fn is_ticked(&self, field: Field) -> bool {
        match field {
            Field::Cpu => self.preferences.settings().cpu,
            Field::Touch => self.preferences.settings().touch,
            Field::Pictures => self.preferences.settings().pictures,
            Field::PicturePause => self.preferences.settings().picture_pause,
            Field::Tones => self.preferences.settings().tones,
            Field::Pinyin => self.preferences.settings().pinyin,
            Field::AutoTranslate => self.preferences.settings().auto_translate,
            _ => self.auto_queue.is_on(),
        }
    }
}

/// The rows' parts.
#[derive(SystemParam)]
pub struct Rows<'w, 's> {
    labels: Query<'w, 's, (&'static Field, &'static mut UiWidget), With<FieldLabel>>,
    groups: Query<'w, 's, &'static Field, With<RadioGroup>>,
    radios: Query<
        'w,
        's,
        (
            Entity,
            &'static Choice,
            &'static ChildOf,
            &'static mut UiLabel,
            &'static mut Node,
            Has<Checked>,
        ),
    >,
    boxes: Query<
        'w,
        's,
        (Entity, &'static Field, &'static mut UiLabel, Has<Checked>),
        (With<Checkbox>, bevy_ecs::query::Without<Choice>),
    >,
    notes: Query<'w, 's, (&'static Note, &'static mut UiWidget), bevy_ecs::query::Without<Field>>,
    voices: Query<
        'w,
        's,
        &'static mut UiWidget,
        (
            With<VoiceShown>,
            bevy_ecs::query::Without<FieldLabel>,
            bevy_ecs::query::Without<Note>,
        ),
    >,
}

/// Draws every row as the settings and the form now stand.
///
/// A move between rows moves only the marks; the rest is rewritten only
/// where it differs, since a radio given a width lays the form out again.
pub fn show_settings(shown: Shown, mut rows: Rows, mut commands: Commands) {
    if !shown.is_changed() {
        return;
    }
    show_marks(&shown, &mut rows);
    if shown.is_restated() {
        show_setters(&shown, &mut rows, &mut commands);
        show_notes(&shown, &mut rows);
    }
}

/// The rows' labels, the one the form is on marked.
fn show_marks(shown: &Shown, rows: &mut Rows) {
    let theme = shown.look.theme();
    for (field, mut widget) in &mut rows.labels {
        let mark = if *field == shown.form.at {
            CURSOR
        } else {
            UNPICKED
        };
        let line = Line::styled(format!("{mark}{}", label_of(*field)), theme.heading);
        *widget = UiWidget::new(Paragraph::new(line));
    }
}

/// The radios and the boxes, each ticked as its setting stands, and the
/// voice.
fn show_setters(shown: &Shown, rows: &mut Rows, commands: &mut Commands) {
    let settings = shown.preferences.settings();
    let speaker = settings
        .voice
        .speaker_or_default(settings.speaker.as_deref());
    let voice = format!("{} · {speaker}", settings.voice.model_name());
    let room = shown
        .room()
        .saturating_sub(LABEL_CELLS + display_width(OPENS));
    let voice = format!("{}{OPENS}", clipped_end(&voice, room));
    for mut widget in &mut rows.voices {
        *widget = UiWidget::new(Paragraph::new(voice.clone()));
    }
    for (radio, choice, parent, mut label, mut node, is_checked) in &mut rows.radios {
        let Ok(field) = rows.groups.get(parent.parent()) else {
            continue;
        };
        let said = choice_label(*field, choice.0);
        set_width(&mut node, radio_cells(&said));
        relabel(&mut label, said);
        let should_be = chosen(settings, *field) == choice.0;
        set_checked(commands, radio, is_checked, should_be);
    }
    let room = shown.room().saturating_sub(LABEL_CELLS + MARK_CELLS);
    for (entity, field, mut label, is_checked) in &mut rows.boxes {
        relabel(&mut label, clipped_end(&box_label(*field), room).into());
        set_checked(commands, entity, is_checked, shown.is_ticked(*field));
    }
}

/// Gives `label` what it says, where that changes it.
pub(super) fn relabel(label: &mut Mut<UiLabel>, said: Cow<'static, str>) {
    let line = Line::raw(said);
    if label.0 != line {
        label.0 = line;
    }
}

/// The lines that say rather than set: the headings, and the keys' note.
fn show_notes(shown: &Shown, rows: &mut Rows) {
    let theme = shown.look.theme();
    for (note, mut widget) in &mut rows.notes {
        let group = match *note {
            Note::Heading(group) => group,
            Note::Keys => {
                let line = keys_note(shown);
                *widget = UiWidget::new(Paragraph::new(line));
                continue;
            }
        };
        let mut spans = vec![Span::styled(
            heading_of(group),
            theme.heading.add_modifier(Modifier::BOLD),
        )];
        if group == Group::Files {
            spans.push(Span::styled(
                format!("  {}", t!("settings.next-start.short")),
                theme.doc,
            ));
        }
        *widget = UiWidget::new(Paragraph::new(Line::from(spans)));
    }
}

/// Where the keys are rebound: the file's `[keys]`, its path cut in the
/// middle to the room the row leaves it.
fn keys_note(shown: &Shown) -> Line<'static> {
    let theme = shown.look.theme();
    let label = t!("settings.keys");
    let words = display_width(&t!("settings.keys.note", file = ""));
    let room = shown.room().saturating_sub(LABEL_CELLS + words);
    let file = clipped_middle(&shown.preferences.file_name(), room);
    let said = t!("settings.keys.note", file = file);
    Line::from(vec![
        Span::styled(
            padded(&format!("{UNPICKED}{label}"), LABEL_CELLS),
            theme.heading,
        ),
        Span::styled(said, theme.doc),
    ])
}

/// Ticks `entity` or clears it, where that changes it.
fn set_checked(commands: &mut Commands, entity: Entity, is_checked: bool, should_be: bool) {
    match (is_checked, should_be) {
        (false, true) => {
            commands.entity(entity).insert(Checked);
        }
        (true, false) => {
            commands.entity(entity).remove::<Checked>();
        }
        _ => {}
    }
}

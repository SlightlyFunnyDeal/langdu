//! The system input method in the window, on only while focus is on what
//! is typed into - a field, the paste box, a picker - so a reader's letter
//! keys are never taken by it. What it commits is typed there as a paste
//! is, the one way text reaches all three.

use bevy_app::{App, PreUpdate};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Entity, IntoScheduleConfigs, Or, Query, Res, With};
use bevy_ecs::system::SystemParam;
use bevy_input_focus::{InputFocus, InputFocusSystems};
use bevy_math::Vec2;
use bevy_window::{Ime, PrimaryWindow, Window};
use plurimus::bevy_ui_widgets::ImeSystems;
use plurimus::input::PasteMessage;
use plurimus::ratatui_core::layout::Position;
use plurimus::terminal::{CellSize, TerminalCursor};
use plurimus::text::{TextEditor, TextInput};
use plurimus::ui::ComputedWidgetArea;
use plurimus::ui::scroll::{ScrollOffset, screen_cell};

pub fn plugin(app: &mut App) {
    app.add_systems(
        PreUpdate,
        (
            type_commits.before(InputFocusSystems::Dispatch),
            aim_the_input_method.after(ImeSystems::ToggleWindowIMEInput),
        ),
    );
}

/// What holds focus, where it is typed into.
#[derive(SystemParam)]
struct Typing<'w, 's> {
    focus: Res<'w, InputFocus>,
    fields: Query<'w, 's, (), Or<(With<TextInput>, With<TextEditor>)>>,
}

impl Typing<'_, '_> {
    /// The focused entity, if it is typed into: a field or an editor. A
    /// file picker keeps its focus on its field.
    fn typed_into(&self) -> Option<Entity> {
        let focused = self.focus.get()?;
        self.fields.contains(focused).then_some(focused)
    }
}

/// Each commit typed where focus is, and dropped where nothing is typed.
fn type_commits(
    typing: Typing,
    mut composed: MessageReader<Ime>,
    mut pastes: MessageWriter<PasteMessage>,
) {
    let is_typed = typing.typed_into().is_some();
    for ime in composed.read() {
        if let (true, Ime::Commit { value, .. }) = (is_typed, ime) {
            pastes.write(PasteMessage(value.clone()));
        }
    }
}

/// Where the caret of what is typed into sits, in the window's cells.
#[derive(SystemParam)]
struct Carets<'w, 's> {
    cursor: Res<'w, TerminalCursor>,
    editors: Query<'w, 's, &'static TextEditor>,
    areas: Query<'w, 's, &'static ComputedWidgetArea>,
}

impl Carets<'_, '_> {
    /// The caret's cell in `typed`: the paste box's from its editor, a
    /// field's as it publishes it for a terminal's cursor, and the first
    /// cell of what shows none, a selection.
    fn caret(&self, typed: Entity) -> Option<Position> {
        let area = self.areas.get(typed).ok()?.0;
        let Ok(editor) = self.editors.get(typed) else {
            return Some(self.cursor.cell.unwrap_or(area.as_position()));
        };
        let text = editor.lock();
        let (caret, (top, left)) = (text.screen_cursor(), text.scroll_offset());
        let cell = |at: usize| u16::try_from(at).unwrap_or(u16::MAX);
        let content = Position::new(cell(caret.col), cell(caret.row));
        screen_cell(content, area, Some(&ScrollOffset(Position::new(left, top))))
    }
}

/// Turns the input method on over what is typed into, its candidates
/// under the caret, and off everywhere else; after upstream's own toggle,
/// which knows only its own fields and would turn it off.
fn aim_the_input_method(
    typing: Typing,
    carets: Carets,
    cell: Res<CellSize>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let typed_into = typing.typed_into();
    if window.ime_enabled != typed_into.is_some() {
        window.ime_enabled = typed_into.is_some();
    }
    let Some(caret) = typed_into.and_then(|typed| carets.caret(typed)) else {
        return;
    };
    let position = Vec2::new(f32::from(caret.x), f32::from(caret.y) + 1.0) * cell.vec();
    if window.ime_position != position {
        window.ime_position = position;
    }
}

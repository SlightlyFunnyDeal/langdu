//! What a box over the page is filled in with: a labelled field, a picker
//! over a directory, and Tab moving between the two, shared by the Open
//! overlay and the box a dictionary is imported in.

use std::path::{Path, PathBuf};

use bevy_app::{App, PostUpdate};
use bevy_ecs::bundle::Bundle;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, Component, Entity, Mut, On, Query, Res};
use bevy_ecs::system::EntityCommands;
use bevy_input::keyboard::KeyboardInput;
use bevy_input_focus::FocusedInput;
use bevy_ui::{FlexDirection, Node};
use plurimus::input::HeldModifiers;
use plurimus::ratatui_core::layout::Size;
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::text::{TextPlaceholder, text_field};
use plurimus::ui::keys::{Key, KeyBinding, first_bound};
use plurimus::ui::scroll::ScrollArea;
use plurimus::widget::UiWidget;
use plurimus::widgets::{ActiveDescendant, ListBoxCursor, file_picker, listbox};
use rust_i18n::t;

use crate::ui::chrome::keys::TakesKeys;
use crate::ui::chrome::layout::{CURSOR, cols, growing, placed, rows};
use crate::ui::chrome::theme::Theme;
use crate::ui::text::display_width;

/// A box's outer size: a path and the rows under it.
pub const FORM_COLS: u16 = 72;
pub const FORM_ROWS: u16 = 20;

/// The cells between a field's label and the field.
const LABEL_GAP: &str = "  ";

/// A field's label, with the cells between it and the field.
pub fn label(said: &str) -> String {
    format!("{said}{LABEL_GAP}")
}

/// Has every field's hint dimmed in the theme worn.
pub fn add_hints(app: &mut App) {
    app.add_systems(PostUpdate, dim_hints);
}

/// A hint an empty field shows of what it takes, in the theme's dim, which
/// [`dim_hints`] puts on.
pub fn placeholder(hint: &str) -> TextPlaceholder {
    TextPlaceholder(Line::raw(hint.to_owned()))
}

/// Dims every field's hint in the theme worn, as one appears and as the
/// theme changes.
fn dim_hints(theme: Res<Theme>, mut hints: Query<Mut<TextPlaceholder>>) {
    let is_changed = theme.is_changed();
    for mut hint in &mut hints {
        if is_changed || hint.is_added() {
            hint.0.style = theme.doc;
        }
    }
}

/// A row under `parent` of `said` and, beside it, an empty field, which is
/// what this answers with for the caller to mark and observe.
pub fn spawn_labelled_field<'a>(
    commands: &'a mut Commands,
    parent: Entity,
    said: &str,
) -> EntityCommands<'a> {
    let row = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                ..rows(1.0)
            },
            ChildOf(parent),
        ))
        .id();
    let said = label(said);
    let width = f32::from(display_width(&said));
    commands.spawn((
        UiWidget::new(Paragraph::new(said)),
        placed(),
        cols(width),
        ChildOf(row),
    ));
    commands.spawn((text_field(""), placed(), growing(), ChildOf(row)))
}

/// Which way Tab moves, onward or back under Shift, taking the key from
/// every part beneath; a repeat, or Tab under any other modifier, is left
/// to whatever asks for it.
pub fn tab_step(
    pressed: &mut On<FocusedInput<KeyboardInput>>,
    held: &HeldModifiers,
) -> Option<bool> {
    const STEPS: [(KeyBinding, bool); 2] = [
        (KeyBinding::new(Key::Tab).with_shift(), false),
        (KeyBinding::new(Key::Tab), true),
    ];
    if pressed.input.repeat {
        return None;
    }
    let onward = first_bound(&STEPS, &pressed.input, held.get())?;
    pressed.propagate(false);
    Some(onward)
}

/// The picker's own keys, less Tab, which moves between a box's parts;
/// Right still completes an entry into the field.
fn picker_keys() -> file_picker::Keys {
    let tab = Key::Tab.into();
    let mut keys = file_picker::Keys::default();
    keys.0.retain(|(binding, _)| *binding != tab);
    keys
}

/// A file picker opened on `start`, worded in the reader's language, the
/// files `is_wanted` takes set apart in the theme's `openable`.
pub fn picker(start: PathBuf, theme: &Theme, is_wanted: fn(&Path) -> bool) -> impl Bundle {
    (
        file_picker::file_picker(start),
        picker_keys(),
        file_picker::Look::default()
            .with_prompt(Line::raw(label(&t!("open.file"))))
            .with_no_match(no_match(theme)),
        decorator(theme, is_wanted),
        Wanted(is_wanted),
        ListBoxCursor(Line::raw(CURSOR)),
    )
}

/// Which files a picker sets apart, kept so a new theme can set them apart
/// in its own style.
#[derive(Component)]
pub struct Wanted(fn(&Path) -> bool);

/// What a picker with no row to list says, in the theme's `doc`.
fn no_match(theme: &Theme) -> Line<'static> {
    Line::styled(t!("file-picker.nothing-matches").into_owned(), theme.doc)
}

/// Sets the files `is_wanted` takes apart in the theme's `openable`.
fn decorator(theme: &Theme, is_wanted: fn(&Path) -> bool) -> file_picker::Decorator {
    let openable = theme.openable;
    file_picker::Decorator(Box::new(move |path| {
        if is_wanted(path) {
            file_picker::RowDecoration::default().with_style(openable)
        } else {
            file_picker::RowDecoration::default()
        }
    }))
}

/// Puts a new theme on every picker already open, which plurimus relists.
pub fn restyle_pickers(
    theme: Res<Theme>,
    mut pickers: Query<(&Wanted, &mut file_picker::Look, &mut file_picker::Decorator)>,
) {
    if !theme.is_changed() || theme.is_added() {
        return;
    }
    for (wanted, mut look, mut decorated) in &mut pickers {
        look.no_match = no_match(&theme);
        *decorated = decorator(&theme, wanted.0);
    }
}

/// A scrolling list that has the keyboard, its cursor on the row `active`.
pub fn list_of_rows(active: Option<Entity>) -> impl Bundle {
    (
        TakesKeys,
        listbox(),
        ListBoxCursor(Line::raw(CURSOR)),
        ScrollArea::new(Size::ZERO),
        ActiveDescendant(active),
        placed(),
    )
}

/// Where a picker opens with nothing to go on: where the reader was
/// started.
pub fn started_in() -> PathBuf {
    std::env::current_dir().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use plurimus::text::TextPlaceholder;

    use crate::ui::chrome::theme::Theme;
    use crate::ui::test_harness::{headless_app, open_overlay, run_command, settle};
    use plurimus::testing::{composed_frame, send_paste};

    /// An empty field hints what it takes.
    #[test]
    fn an_empty_address_field_hints_an_address() {
        let mut app = headless_app();
        run_command(&mut app, "page-open");
        settle(&mut app);

        let frame = composed_frame(&app);
        assert!(frame.contains("https://…"), "{frame}");
        let world = app.world_mut();
        let hint = (world.query::<&TextPlaceholder>().single(world)).expect("one field hints");
        let dim = world.resource::<Theme>().doc;
        assert_eq!(hint.0.style, dim, "the hint is not in the theme's dim");
    }

    /// The picker says in the reader's language when nothing it can list
    /// matches what is typed.
    #[test]
    fn the_picker_says_when_no_file_matches() {
        let mut app = headless_app();
        open_overlay(&mut app);
        send_paste(&mut app, "/沒有這個目錄/也沒有這個檔案");
        settle(&mut app);

        let frame = composed_frame(&app);
        assert!(frame.contains("沒 有 相 符 的 檔 案"), "{frame}");
        assert!(!frame.contains("no match"), "{frame}");
        let doc = app
            .world()
            .resource::<crate::ui::chrome::theme::Theme>()
            .doc;
        assert!(
            crate::ui::test_harness::is_drawn_in(&app, "符", doc),
            "drawn as the others are"
        );
    }
}

//! The overlays a book is opened from, one for each way in: a file chosen
//! in the picker, a page named by its address, and a pasted text.

use crate::client::files;
use crate::common::command::{Args, Outcome, book};
use std::borrow::Cow;

use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Bundle, Commands, Component, Entity, On, Query, Res, ResMut};
use bevy_ecs::system::{In, SystemParam};
use plurimus::ratatui_textarea::CursorMove;
use plurimus::text::{Submit, TextChanged, TextEditor};
use rust_i18n::t;

use super::picker::{picked_from, spawn_picker};
use super::{
    OpenDraft, OpenOverlay, PageField, PageOverlay, PasteEditor, PasteOverlay, WayIn, open_url,
};
use crate::ui::book::kept::Copies;
use crate::ui::book::position::{Bookmarks, Shelf};
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::form::{FORM_COLS, FORM_ROWS, placeholder, spawn_labelled_field};
use crate::ui::chrome::keys::{Holder, HoldsKeys, Keys, TakesKeys};
use crate::ui::chrome::layout::{growing, placed};
use crate::ui::chrome::overlay::{BORDER, Standing, centred};
use crate::ui::chrome::theme::Theme;

/// The command that reads the paste box, whose key its placeholder names.
const IMPORT_LOAD: &str = book::IMPORT_LOAD.name;

/// The rows the page's box takes: its field, inside its border.
const PAGE_ROWS: u16 = 1 + 2 * BORDER;

/// Opens the `Marker` overlay titled `title`, `cols` by `rows`, its keys
/// `holder`'s: what its part is spawned in, unless it stands already.
pub(super) fn stand<Marker: Component + Default>(
    standing: &mut Standing<Marker>,
    commands: &mut Commands,
    title: Cow<'static, str>,
    (cols, rows): (u16, u16),
    holder: Holder,
) -> Option<Entity> {
    let inside = standing.open(commands, title, centred(cols, rows))?;
    commands.entity(inside).insert((WayIn, HoldsKeys(holder)));
    Some(inside)
}

/// What opening the file picker reaches: where it opens, which is where
/// the open book or the last one read came from, and the style its books
/// are set in.
#[derive(SystemParam)]
pub struct Picking<'w, 's> {
    standing: Standing<'w, 's, OpenOverlay>,
    shelf: ResMut<'w, Shelf>,
    bookmarks: Res<'w, Bookmarks>,
    theme: Res<'w, Theme>,
    copies: Res<'w, Copies>,
    commands: Commands<'w, 's>,
}

/// Opens the file picker over the page, unless it stands already: the
/// bookmarks read again only where one was written since they last were.
pub fn open_file_box(_: In<Args>, mut picking: Picking) -> Outcome {
    if files::choose() {
        return Outcome::Done;
    }
    let size = (FORM_COLS, FORM_ROWS);
    let title = t!("open.title");
    let commands = &mut picking.commands;
    let standing = &mut picking.standing;
    let Some(inside) = stand(standing, commands, title, size, Holder::Choosing) else {
        return Outcome::Done;
    };
    picking.shelf.refresh(&picking.bookmarks);
    let open = picking.bookmarks.origin();
    let start = picked_from(open, &picking.shelf, &picking.copies);
    spawn_picker(commands, inside, start, &picking.theme);
    Outcome::Done
}

/// Opens the box a page's address is typed into.
pub fn open_page_box(
    _: In<Args>,
    mut standing: Standing<PageOverlay>,
    mut commands: Commands,
) -> Outcome {
    let size = (FORM_COLS, PAGE_ROWS);
    let title = t!("open.page.title");
    if let Some(inside) = stand(&mut standing, &mut commands, title, size, Holder::Choosing) {
        spawn_labelled_field(&mut commands, inside, &t!("open.page"))
            .insert((PageField, TakesKeys, placeholder(&t!("form.address.hint"))))
            .observe(open_page);
    }
    Outcome::Done
}

/// Opens the page named, the way `url-open` does: the field is that
/// command with its address typed in.
fn open_page(submitted: On<Submit>, registry: Res<Registry>, mut commands: Commands) {
    open_url(&registry, &mut commands, submitted.value.trim());
}

/// Opens the paste box over the page, holding what was left in it with
/// the cursor after it.
pub fn open_paste_box(
    _: In<Args>,
    mut standing: Standing<PasteOverlay>,
    (draft, keys): (Res<OpenDraft>, Res<Keys>),
    mut commands: Commands,
) -> Outcome {
    let size = (FORM_COLS, FORM_ROWS);
    let title = t!("open.paste.title");
    let Some(inside) = stand(&mut standing, &mut commands, title, size, Holder::Import) else {
        return Outcome::Done;
    };
    commands
        .spawn((paste_editor(&draft.0, &keys), ChildOf(inside)))
        .observe(keep_draft);
    Outcome::Done
}

/// The paste box itself, its placeholder naming the key that reads it.
fn paste_editor(draft: &str, keys: &Keys) -> impl Bundle {
    let editor = TextEditor::new(draft);
    {
        let mut area = editor.lock();
        let key = keys.key_for(IMPORT_LOAD).unwrap_or_default();
        area.set_placeholder_text(t!("open.paste.placeholder", key = key));
        area.move_cursor(CursorMove::Bottom);
        area.move_cursor(CursorMove::End);
    }
    (PasteEditor, TakesKeys, editor, placed(), growing())
}

/// Keeps what the paste box holds as it is edited, so closing the overlay
/// by whichever way loses none of it.
fn keep_draft(changed: On<TextChanged>, editors: Query<&TextEditor>, mut draft: ResMut<OpenDraft>) {
    if let Ok(editor) = editors.get(changed.entity) {
        draft.0 = editor.lock().lines().join("\n");
    }
}

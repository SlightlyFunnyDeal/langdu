//! The books read before, newest first, from what their bookmarks say:
//! an overlay of their own, each row saying where the book was left and
//! how long ago.

mod unlisted;

use std::path::{Path, PathBuf};
use web_time::SystemTime;

use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{
    Children, Commands, Component, Entity, On, Query, Res, ResMut, With, World,
};
use bevy_ecs::system::{In, SystemParam};
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::ui::ValueChange;
use plurimus::widget::UiWidget;
use plurimus::widgets::{ActiveDescendant, ListItemTrailing, list_item};
use rust_i18n::t;

use self::unlisted::Naming;
use super::parts::stand;
use super::{Opening, RecentOverlay};
use crate::client::files;
use crate::ui::book::position::{Bookmarks, Recent, Shelf};
use crate::ui::chrome::ago::ago;
use crate::ui::chrome::command::registry::Registry;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::form::{FORM_COLS, FORM_ROWS, list_of_rows};
use crate::ui::chrome::keys::{Holder, TakesKeys};
use crate::ui::chrome::layout::{growing, placed};
use crate::ui::chrome::mouse::Clicked;
use crate::ui::chrome::overlay::{BORDER, Standing};
use crate::ui::chrome::toast::Toasts;

use crate::common::command::{Args, Outcome};
use crate::common::naming::chapter_beside;
use crate::ui::book::kept::Copies;

/// What stands between where a book was left and when.
const DETAIL_SEPARATOR: &str = " · ";

/// The list of books read before.
#[derive(Component, Debug)]
pub struct RecentList;

/// One row: where its book is opened from, its bookmarks, and its title.
#[derive(Component, Debug)]
pub struct RecentRow {
    origin: PathBuf,
    files: Vec<PathBuf>,
    title: String,
}

/// What opening the list reaches: the books, read again only where a
/// bookmark was written since they last were.
#[derive(SystemParam)]
pub struct Shelving<'w, 's> {
    standing: Standing<'w, 's, RecentOverlay>,
    shelf: ResMut<'w, Shelf>,
    bookmarks: Res<'w, Bookmarks>,
    naming: Naming<'w>,
    commands: Commands<'w, 's>,
}

/// Opens the list of books read before over the page, as tall as it is
/// long, the cursor on the book read last; after them, the kept copies that
/// no list names.
pub fn open_recent_box(_: In<Args>, mut shelving: Shelving) -> Outcome {
    shelving.shelf.refresh(&shelving.bookmarks);
    let read = shelving.shelf.books();
    let books = [read, &shelving.naming.unlisted(read)].concat();
    let listed = u16::try_from(books.len()).unwrap_or(u16::MAX).max(1);
    let rows = listed.saturating_add(2 * BORDER).min(FORM_ROWS);
    let title = t!("open.recent.title");
    let commands = &mut shelving.commands;
    let size = (FORM_COLS, rows);
    let standing = &mut shelving.standing;
    let Some(inside) = stand(standing, commands, title, size, Holder::Recent) else {
        return Outcome::Done;
    };
    if books.is_empty() {
        let nothing = Paragraph::new(t!("open.recent.none"));
        let parts = (UiWidget::new(nothing), TakesKeys, placed(), growing());
        commands.spawn((parts, ChildOf(inside)));
        return Outcome::Done;
    }
    let now = SystemTime::now();
    let rows: Vec<Entity> = (books.into_iter())
        .map(|recent| commands.spawn(row(recent, now)).id())
        .collect();
    commands
        .spawn((
            RecentList,
            list_of_rows(rows.first().copied()),
            growing(),
            ChildOf(inside),
        ))
        .add_children(&rows)
        .observe(open_recent);
    Outcome::Done
}

/// One book's row: its title, and at the right where it was left, unless
/// that is a chapter called as the book is, and how long before `now`.
fn row(
    recent: Recent,
    now: SystemTime,
) -> (impl bevy_ecs::prelude::Bundle, ListItemTrailing, RecentRow) {
    let title = if recent.title.is_empty() {
        recent.origin.display().to_string()
    } else {
        recent.title
    };
    let since = now.duration_since(recent.read_at).unwrap_or_default();
    let chapter = chapter_beside(&title, &recent.chapter);
    let detail = if chapter.is_empty() {
        ago(since).into_owned()
    } else {
        format!("{}{DETAIL_SEPARATOR}{}", chapter, ago(since))
    };
    (
        list_item(title.clone()),
        ListItemTrailing(Line::raw(detail)),
        RecentRow {
            origin: recent.origin,
            files: recent.files,
            title,
        },
    )
}

/// Opens the book a row names, by Enter or a double click: a file or a
/// kept copy at once, a page by its copy or by fetching it.
fn open_recent(
    chosen: On<ValueChange<Entity>>,
    (rows, clicked): (Query<&RecentRow>, Res<Clicked>),
    (registry, mut toasts): (Res<Registry>, ResMut<Toasts>),
    mut opening: Opening,
) {
    let Ok(RecentRow { origin, .. }) = rows.get(chosen.value) else {
        return;
    };
    if clicked.is_single() {
        return;
    }

    opening.open_origin(&registry, origin, &mut toasts);
}

/// What taking a book off the list reaches.
#[derive(SystemParam)]
pub struct Forgetting<'w, 's> {
    lists: Query<'w, 's, (Entity, &'static ActiveDescendant), With<RecentList>>,
    rows: Query<'w, 's, &'static RecentRow>,
    bookmarks: Res<'w, Bookmarks>,
    shelf: ResMut<'w, Shelf>,
    naming: Naming<'w>,
    confirm: ResMut<'w, Confirm>,
}

/// Asks before taking the book in hand off the list, with the copy kept of
/// it where there is one and nothing else names it; a reader's own file is
/// only forgotten, and the book being read is refused, its bookmark being
/// written again on leaving.
pub fn remove_recent(_: In<Args>, mut forgetting: Forgetting) -> Outcome {
    let Some((list, ActiveDescendant(Some(at)))) = forgetting.lists.iter().next() else {
        return Outcome::Done;
    };
    let Ok(row) = forgetting.rows.get(*at) else {
        return Outcome::Done;
    };
    if forgetting.bookmarks.origin() == Some(row.origin.as_path()) {
        return Outcome::refused(t!("recent.is-open"));
    }
    // A row taken off since the list opened no longer names its copy.
    forgetting.shelf.refresh(&forgetting.bookmarks);
    let naming = &forgetting.naming;
    let others = (forgetting.shelf.books().iter()).filter(|book| !book.is_from(&row.origin));
    let (message, copy) = match naming.copies.copy_of(&row.origin) {
        None if files::keeps_book(&row.origin) => (
            t!("confirm.remove-recent.message", title = row.title),
            Some(row.origin.clone()),
        ),
        None => (t!("confirm.remove-recent.forget", title = row.title), None),
        Some(copy) if naming.named(others).contains(&copy) => {
            (t!("confirm.remove-recent.kept", title = row.title), None)
        }
        Some(copy) => (
            t!("confirm.remove-recent.message", title = row.title),
            Some(copy),
        ),
    };
    let (files, title, at) = (row.files.clone(), row.title.clone(), *at);
    forgetting.confirm.ask_destructive(
        t!("confirm.remove-recent.title"),
        message,
        t!("confirm.remove-recent.primary"),
        move |world: &mut World| forget(world, (&files, copy.as_deref()), (list, at), &title),
    );
    Outcome::Done
}

/// Takes the row `at` of `list` away: its bookmarks, its copy where that
/// goes too, and the row itself, saying which book went.
fn forget(
    world: &mut World,
    (files, copy): (&[PathBuf], Option<&Path>),
    (list, at): (Entity, Entity),
    title: &str,
) {
    for file in files {
        let _ = files::remove(file);
    }
    if let Some(copy) = copy {
        world.resource::<Copies>().remove(copy);
    }
    world.resource_mut::<Shelf>().mark_stale();
    drop_row(world, list, at);
    world
        .resource_mut::<Toasts>()
        .say(t!("recent.removed", title = title));
}

/// Takes `row` out of `list`, the cursor on the row after it, else the one
/// before.
fn drop_row(world: &mut World, list: Entity, row: Entity) {
    let rows: Vec<Entity> = world
        .get::<Children>(list)
        .map(|children| children.iter().copied().collect())
        .unwrap_or_default();
    let at = rows.iter().position(|each| *each == row);
    let next = at.and_then(|at| {
        rows.get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| rows.get(before)))
    });
    world.despawn(row);
    world
        .entity_mut(list)
        .insert(ActiveDescendant(next.copied()));
}

#[cfg(test)]
mod tests;

//! The jobs tab of the settings overlay: what the queue holds, and what a
//! key does to it.
//!
//! One row per task - a fetch, an export, an import - then one per job, in
//! queue order. The table's own keys move the cursor and check rows;
//! everything that changes the queue is a command, so a reader may drive
//! it from the palette without coming here at all.
//!
//! A command acts on the checked rows when any are checked and on the row
//! under the cursor otherwise, which is what lets one key mean both "this
//! one" and "these five" without a second key for the plural. Both are
//! kept in [`Picked`] rather than read off the rows, which go as the
//! overlay closes.

use crate::common::command::{IN_A_PAGE, other, voice};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{
    Added, Children, Commands, Component, Entity, Local, Query, Ref, RemovedComponents, Res,
    ResMut, Resource, With, Without,
};
use bevy_ecs::system::SystemParam;
use bevy_ui::{Node, PositionType, UiRect, Val};
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::{Constraint, Rect, Size};
use plurimus::ratatui_core::text::Line;
use plurimus::ratatui_core::widgets::Widget;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::ui::Checked;
use plurimus::ui::scroll::ScrollArea;
use plurimus::widget::{TerminalWidget, UiWidget};
use plurimus::widgets::{
    ActiveDescendant, TableColumns, TableCursor, TableHeader, TableMultiSelect, TableSelection,
    table, table_header, table_row,
};

use crate::ui::chrome::keys::{Holder, HoldsKeys, Keys, TakesKeys};
use crate::ui::chrome::layout::{CURSOR, growing, placed, rows};
use crate::ui::queue::jobs::{Job, JobId, Jobs};
use crate::ui::queue::kept::Kept;
use crate::ui::queue::tasks::{TaskId, Tasks};
use crate::ui::reading::wrap::wrapped;
use crate::ui::settings::SaidIn;
use crate::ui::text::display_width;
use rust_i18n::t;

/// What the columns are called.
fn columns() -> [String; 4] {
    [
        t!("jobs.column.chapter").into_owned(),
        t!("jobs.column.kind").into_owned(),
        t!("jobs.column.status").into_owned(),
        t!("jobs.column.progress").into_owned(),
    ]
}

/// The least the title column is given, the three short ones being as wide
/// as what they hold: a chapter name is the one thing here that can be
/// long.
const TITLE_LEAST: u16 = 10;

/// How the columns divide the width for `rows` under `header`: each short
/// column as wide as the widest it holds, and the title what they leave.
fn widths(header: &[String; 4], rows: &[[String; 4]]) -> Vec<Constraint> {
    let widest = |column: usize| {
        rows.iter()
            .map(|row| &row[column])
            .chain(std::iter::once(&header[column]))
            .map(|cell| display_width(cell))
            .max()
            .unwrap_or(0)
    };
    let mut widths = vec![Constraint::Min(TITLE_LEAST)];
    widths.extend((1..header.len()).map(|column| Constraint::Length(widest(column))));
    widths
}

/// Rows the empty state stands below: the header, and one clear.
const EMPTY_TOP: f32 = 2.0;

/// What the board says where the queue holds nothing.
#[derive(Component, Debug)]
pub struct JobsEmpty;

/// The empty state, folded to the width it is drawn at.
#[derive(Debug)]
struct Nothing(String);

impl TerminalWidget for Nothing {
    fn render(&self, area: Rect, buffer: &mut Buffer) {
        let lines = wrapped(std::slice::from_ref(&self.0), area.width).join("\n");
        Widget::render(Paragraph::new(lines), area, buffer);
    }
}

/// What the empty state says: how to queue something, by the keys bound.
fn nothing_queued(keys: &Keys) -> String {
    let play = keys.key_for(PLAYBACK).unwrap_or_default();
    let palette = keys.key_for(other::PALETTE_OPEN.name).unwrap_or_default();
    if IN_A_PAGE {
        t!("jobs.empty-in-a-page", play = play, palette = palette).into_owned()
    } else {
        t!("jobs.empty", play = play, palette = palette).into_owned()
    }
}

/// The command whose key reads aloud, which queues the chapter read.
const PLAYBACK: &str = voice::PLAYBACK_TOGGLE.name;

/// The table itself.
#[derive(Component, Debug)]
pub struct JobsTable;

/// The column names over it: a table of its own, since one that scrolls
/// takes its header with it.
#[derive(Component, Debug)]
pub struct JobsHeader;

/// One row, and the task or the job it stands for.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardRow {
    /// A piece of one-off work.
    Task(TaskId),
    /// A chapter queued.
    Job(JobId),
}

/// The board's panel in the settings overlay.
#[derive(Component, Debug, Default)]
pub struct JobsRoot;

/// How many rows the board holds: the tasks, then the jobs.
#[must_use]
pub fn queued(tasks: &Tasks, jobs: &Jobs) -> usize {
    board_rows(tasks, jobs).count()
}

/// The header's node, its columns standing over the rows' own: past the
/// cursor the rows are drawn after, and short of the column a scrolled
/// table keeps for its bar.
fn header_node() -> Node {
    Node {
        width: Val::Auto,
        margin: UiRect {
            left: Val::Em(f32::from(display_width(CURSOR))),
            right: Val::Em(1.0),
            ..UiRect::ZERO
        },
        ..rows(1.0)
    }
}

/// Spawns the header, the table and the empty state under `inside`.
pub fn spawn_board(commands: &mut Commands, inside: Entity) {
    let header = commands
        .spawn((
            JobsHeader,
            table(widths(&columns(), &[])),
            placed(),
            header_node(),
            ChildOf(inside),
        ))
        .id();
    commands.spawn((table_header(columns()), ChildOf(header)));
    commands.spawn((
        JobsTable,
        HoldsKeys(Holder::Jobs),
        TakesKeys,
        table(widths(&columns(), &[])),
        TableSelection::Row,
        TableMultiSelect,
        TableCursor(Line::raw(CURSOR)),
        ScrollArea::new(Size::ZERO),
        placed(),
        growing(),
        ChildOf(inside),
    ));
    commands.spawn((
        JobsEmpty,
        UiWidget::default(),
        placed(),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Rem(EMPTY_TOP),
            bottom: Val::ZERO,
            left: Val::Em(EMPTY_SIDE),
            right: Val::Em(EMPTY_SIDE),
            ..Node::default()
        },
        ChildOf(inside),
    ));
}

/// The cells either side of the empty state.
const EMPTY_SIDE: f32 = 2.0;

/// Keeps the rows saying what the tasks and the queue hold.
///
/// Rebuilt when the board opens, and when either list or either cache
/// moves, a cache being what a job's progress is counted against.
pub fn show_board(
    mut commands: Commands,
    (jobs, tasks, said_in): (Res<Jobs>, Res<Tasks>, Res<SaidIn>),
    (kept, mut chosen): (Kept, ResMut<Picked>),
    tables: Query<(Entity, Option<&Children>, Option<&TableColumns>), With<JobsTable>>,
    (opened, hung): (Query<(), Added<JobsTable>>, Hung),
) {
    let is_moved = jobs.is_changed() || tasks.is_changed() || kept.is_changed();
    if !is_moved && !said_in.is_changed() && opened.is_empty() {
        return;
    }
    if is_moved && !chosen.checked.is_empty() {
        let checked = std::mem::take(&mut chosen.checked);
        chosen.checked = (checked.into_iter())
            .filter(|row| board_rows(&tasks, &jobs).any(|listed| listed == *row))
            .collect();
    }
    let Ok((table, children, laid_out)) = tables.single() else {
        return;
    };
    let header = columns();
    if said_in.is_changed() {
        for row in &hung.headers {
            commands.entity(row).insert(table_row(header.clone()));
        }
    }
    for row in children.into_iter().flatten() {
        if hung.rows.contains(*row) {
            commands.entity(*row).despawn();
        }
    }
    let kept = kept.kept();
    let (rows, cells): (Vec<BoardRow>, Vec<[String; 4]>) = (tasks.rows())
        .map(|task| (BoardRow::Task(task.id()), task.cells()))
        .chain((jobs.rows().iter()).map(|job| (BoardRow::Job(job.id()), cells(job, &kept))))
        .unzip();
    let laid = widths(&header, &cells);
    let spawned: Vec<Entity> = (rows.into_iter().zip(cells))
        .map(|(row, cells)| {
            let mut spawned = commands.spawn((row, table_row(cells)));
            if chosen.checked.contains(&row) {
                spawned.insert(Checked);
            }
            spawned.id()
        })
        .collect();
    commands.entity(table).add_children(&spawned);
    // A table given its columns lays itself out again, hidden or not.
    if laid_out.is_none_or(|columns| columns.0 != laid) {
        for table in hung.names.iter().chain([table]) {
            commands.entity(table).insert(TableColumns(laid.clone()));
        }
    }
}

/// Says how to queue something while the board lists nothing, and nothing
/// once it lists a task or a job: written as the board opens, and
/// otherwise only where that flips or is said in another language.
pub fn show_empty_board(
    (jobs, tasks, keys, said_in): (Res<Jobs>, Res<Tasks>, Res<Keys>, Res<SaidIn>),
    mut was_empty: Local<Option<bool>>,
    (opened, mut empty): (
        Query<(), Added<JobsEmpty>>,
        Query<&mut UiWidget, With<JobsEmpty>>,
    ),
) {
    let is_opened = !opened.is_empty();
    if !jobs.is_changed() && !tasks.is_changed() && !said_in.is_changed() && !is_opened {
        return;
    }
    let is_empty = jobs.rows().is_empty() && tasks.rows().next().is_none();
    if *was_empty == Some(is_empty) && !said_in.is_changed() && !is_opened {
        return;
    }
    *was_empty = Some(is_empty);
    for mut widget in &mut empty {
        *widget = if is_empty {
            UiWidget::new(Nothing(nothing_queued(&keys)))
        } else {
            UiWidget::default()
        };
    }
}

/// What the rows are hung on, and what the cursor is looked up through.
#[derive(SystemParam)]
pub struct Hung<'w, 's> {
    names: Query<'w, 's, Entity, With<JobsHeader>>,
    headers: Query<'w, 's, Entity, (With<TableHeader>, Without<Children>)>,
    rows: Query<'w, 's, (), With<BoardRow>>,
}

/// Keeps the cursor on the task or the job it was on, and otherwise on
/// the first chapter, or the first row where there is none: the queue's
/// keys are what the board is for, and a task row refuses all but one.
/// A task row the cursor was only put on for want of a chapter gives way
/// to the first one queued.
///
/// Every frame, open or not, so a command from the palette means the row
/// the board would open on. Apart from the rebuild because it has to run
/// after it: the rows are rebuilt whenever a clip lands or a task is
/// noted, which despawns the entity the cursor named, so the row it rested
/// on is found again among the new ones.
pub fn rest_cursor(
    tables: Query<(Entity, Ref<Children>, Ref<ActiveDescendant>), With<JobsTable>>,
    rows: Query<&BoardRow>,
    (jobs, tasks): (Res<Jobs>, Res<Tasks>),
    mut chosen: ResMut<Picked>,
    mut commands: Commands,
) {
    let table = tables.single().ok();
    let is_redrawn = (table.as_ref())
        .is_some_and(|(_, children, cursor)| children.is_changed() || cursor.is_changed());
    if !is_redrawn && !jobs.is_changed() && !tasks.is_changed() && !chosen.is_changed() {
        return;
    }
    let row_of = |entity: Entity| rows.get(entity).ok().copied();
    let under = (table.as_ref())
        .and_then(|(_, _, cursor)| cursor.0)
        .and_then(row_of);
    let defaulted = chosen.defaulted;
    let resting = (under.or(chosen.cursor))
        .filter(|row| !matches!(row, BoardRow::Task(_)) || Some(*row) != defaulted);
    let listed = || board_rows(&tasks, &jobs);
    let kept = resting.filter(|resting| listed().any(|row| row == *resting));
    let landed = kept.or_else(|| {
        (listed().find(|row| matches!(row, BoardRow::Job(_)))).or_else(|| listed().next())
    });
    let defaulted = if kept.is_some() { defaulted } else { landed };
    if (chosen.cursor, chosen.defaulted) != (landed, defaulted) {
        (chosen.cursor, chosen.defaulted) = (landed, defaulted);
    }
    let Some((table, children, cursor)) = table else {
        return;
    };
    let drawn = children
        .iter()
        .copied()
        .find(|row| landed.is_some() && row_of(*row) == landed);
    if cursor.0 != drawn {
        commands.entity(table).insert(ActiveDescendant(drawn));
    }
}

/// Keeps [`Picked`]'s checked rows to the board's while it stands, the
/// table's own key being what checks one.
pub fn remember_checked(
    tables: Query<(), With<JobsTable>>,
    checked: Query<&BoardRow, With<Checked>>,
    newly: Query<(), (With<BoardRow>, Added<Checked>)>,
    mut unchecked: RemovedComponents<Checked>,
    mut chosen: ResMut<Picked>,
) {
    let is_unchecked = unchecked.read().count() > 0;
    if tables.is_empty() || (newly.is_empty() && !is_unchecked) {
        return;
    }
    chosen.checked = checked.iter().copied().collect();
}

/// Every row the board lists, in its order: the tasks, then the queue.
fn board_rows<'a>(tasks: &'a Tasks, jobs: &'a Jobs) -> impl Iterator<Item = BoardRow> + 'a {
    (tasks.rows().map(|task| BoardRow::Task(task.id())))
        .chain(jobs.rows().iter().map(|job| BoardRow::Job(job.id())))
}

/// What one row says: what it works, what it asks for, where it stands,
/// and how far it has got.
fn cells(job: &Job, kept: &crate::client::queue::kept::Kept) -> [String; 4] {
    let (answered, total) = job.progress(kept);
    let status = match job.unmet() {
        0 => job.status().label().into_owned(),
        unmet => t!(
            "jobs.status.unmet",
            status = job.status().label(),
            count = unmet
        )
        .into_owned(),
    };
    [
        job.title().to_owned(),
        job.kind().label().into_owned(),
        status,
        format!("{answered}/{total}"),
    ]
}

/// The rows a command acts on: those checked, or the one under the
/// cursor, whether the board is open or not.
#[derive(Resource, Debug, Default)]
pub struct Picked {
    checked: Vec<BoardRow>,
    cursor: Option<BoardRow>,
    /// The row the cursor was put on for want of one of its own.
    defaulted: Option<BoardRow>,
}

impl Picked {
    /// The jobs a key means, in the order the queue holds them.
    pub fn jobs(&self, jobs: &Jobs) -> Vec<JobId> {
        let picked = self.picked();
        jobs.rows()
            .iter()
            .map(Job::id)
            .filter(|id| picked.contains(&BoardRow::Job(*id)))
            .collect()
    }

    /// The tasks a key means.
    pub fn tasks(&self) -> Vec<TaskId> {
        self.picked()
            .into_iter()
            .filter_map(|row| match row {
                BoardRow::Task(id) => Some(id),
                BoardRow::Job(_) => None,
            })
            .collect()
    }

    /// Whether a key means any task.
    pub fn has_task(&self) -> bool {
        self.picked()
            .iter()
            .any(|row| matches!(row, BoardRow::Task(_)))
    }

    /// The rows checked, or the one the cursor is on.
    fn picked(&self) -> Vec<BoardRow> {
        if self.checked.is_empty() {
            self.cursor.into_iter().collect()
        } else {
            self.checked.clone()
        }
    }
}

#[cfg(test)]
mod tests;

//! The table of contents: a list of the book's places, docked beside the
//! page.
//!
//! A pane inside the reader rather than a screen of its own, since a
//! reader looking for a chapter has not stopped reading; the page narrows
//! to what is left and lays itself out again, the way it does for a
//! resize.

pub mod dock;

use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query, Res, ResMut, With, Without};
use bevy_ecs::system::{In, SystemParam};
use bevy_input_focus::InputFocus;
use plurimus::ratatui_core::symbols::border;
use plurimus::ratatui_core::text::{Line, Text};
use plurimus::ui::ValueChange;
use plurimus::ui::style::UiLabel;
use plurimus::widgets::{ListItemText, WidgetBorder, list_item, pane};
use rust_i18n::t;

use crate::common::command::{Args, Outcome};
use crate::ui::book::library::Library;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::form::list_of_rows;
use crate::ui::chrome::keys::{Holder, HoldsKeys};
use crate::ui::chrome::layout::{filling, placed};
use crate::ui::chrome::mouse::Clicked;
use crate::ui::reading::navigate::Focused;
use crate::ui::reading::toc::dock::{Band, sidebar};
use crate::ui::reading::wrap::wrapped;
use crate::ui::settings::SaidIn;
use crate::ui::text::{clipped_end, display_width};
use crate::ui::voice::transport::Transport;

/// What one level of nesting is indented by.
const INDENT: &str = "  ";

/// Cells the box takes beside a label: its two borders and the cursor's
/// gutter.
const DECORATION: u16 = 4;

/// The narrowest and widest the box gets, whatever its labels.
const NARROWEST: u16 = 16;
const WIDEST: u16 = 32;

/// The box the list is drawn in, which is what opening lays out beside
/// the page and closing takes away.
#[derive(Component, Debug)]
pub struct ContentsBox {
    /// Cells a row's label has.
    room: u16,
}

/// The sidebar's list, which is also what holds the keyboard while it is
/// open.
#[derive(Component, Debug)]
pub struct ContentsList;

/// One row, and which of the book's places it names.
#[derive(Component, Debug)]
pub struct ContentsRow {
    chapter: usize,
    offset: usize,
}

/// What opening and closing the sidebar reaches.
#[derive(SystemParam)]
pub struct Contents<'w, 's> {
    commands: Commands<'w, 's>,
    focus: ResMut<'w, InputFocus>,
    boxes: Query<'w, 's, Entity, With<ContentsBox>>,
    bands: Query<'w, 's, Entity, With<Band>>,
}

impl Contents<'_, '_> {
    fn is_open(&self) -> bool {
        !self.boxes.is_empty()
    }

    /// Takes the list away and hands the keyboard back to the reader.
    fn close(&mut self) {
        for boxed in &self.boxes {
            self.commands.entity(boxed).despawn();
            self.focus.clear();
        }
    }
}

/// Words an open list in the language said, as that moves: its title, and
/// the rows, of which the book's own come out as they were.
///
/// The box stays as wide as it opened, so a label longer than it was is cut
/// to it.
pub fn reword_contents(
    said_in: Res<SaidIn>,
    opened: Res<Opened>,
    mut boxes: Query<(&ContentsBox, &mut UiLabel)>,
    lists: Query<&Children, With<ContentsList>>,
    mut rows: Query<(&mut UiLabel, Option<&mut ListItemText>), Without<ContentsBox>>,
) {
    if !said_in.is_changed() {
        return;
    }
    let (Ok((within, mut title)), Ok(list)) = (boxes.single_mut(), lists.single()) else {
        return;
    };
    title.0 = Line::raw(t!("contents.title"));
    for (place, row) in places(&opened).iter().zip(list) {
        let Ok((mut label, text)) = rows.get_mut(*row) else {
            continue;
        };
        label.0 = Line::raw(labelled(place, within.room));
        if let Some(mut text) = text {
            text.0 = in_full(place, within.room);
        }
    }
}

/// Shows the book's places, or puts the list away again.
pub fn toggle_contents(
    _: In<Args>,
    mut contents: Contents,
    opened: Res<Opened>,
    focused: Focused,
    transport: Res<Transport>,
) -> Outcome {
    if contents.is_open() {
        contents.close();
        return Outcome::Done;
    }
    let Ok(band) = contents.bands.single() else {
        return Outcome::Done;
    };
    let places = places(&opened);
    let width = box_width(&places);
    let reached = (opened.index(), Some(byte_reached(&focused, &transport)));
    let resting = places
        .iter()
        .rposition(|place| (place.chapter, place.at) <= reached)
        .unwrap_or(0);
    let rows: Vec<Entity> = places
        .iter()
        .map(|place| spawn_row(&mut contents.commands, place, width - DECORATION))
        .collect();
    let boxed = spawn_box(&mut contents.commands, band, width);
    contents
        .commands
        .spawn((
            ContentsList,
            HoldsKeys(Holder::Contents),
            // The list opens where the reading is, so the first key moves
            // from where the reader stands rather than from the top.
            list_of_rows(rows.get(resting).copied()),
            filling(),
            ChildOf(boxed),
        ))
        .add_children(&rows)
        .observe(jump_to_place);
    Outcome::Done
}

/// The last byte of the sentence the reader is in: the one the voice is
/// reading, which the page follows, or else the focus's.
///
/// The sentence rather than the word, since an entry may point past the
/// start of the word it lands the focus on.
fn byte_reached(focused: &Focused, transport: &Transport) -> usize {
    transport
        .sounding_from()
        .or_else(|| focused.sentence_index())
        .and_then(|sentence| focused.reading().sentence_span(sentence))
        .map_or(0, |span| span.end.saturating_sub(1))
}

/// The box the list is drawn in, beside the page in `band`.
fn spawn_box(commands: &mut Commands, band: Entity, width: u16) -> Entity {
    commands
        .spawn((
            ContentsBox {
                room: width - DECORATION,
            },
            pane(t!("contents.title").into_owned()),
            WidgetBorder(border::ROUNDED),
            sidebar(width),
            placed(),
            ChildOf(band),
        ))
        .id()
}

/// As wide as the longest label needs, its indent counted, within what
/// the box allows.
fn box_width(places: &[Place]) -> u16 {
    let longest = places
        .iter()
        .map(|place| display_width(&place.label))
        .max()
        .unwrap_or(0);
    (longest + DECORATION).clamp(NARROWEST, WIDEST)
}

/// What a row is labelled: cut to `room` cells with its indent counted, or
/// whole for one that points nowhere, which [`in_full`] draws.
fn labelled(place: &Place, room: u16) -> String {
    match place.at {
        Some(_) => clipped_end(&place.label, room),
        None => place.label.clone(),
    }
}

/// What a row that points nowhere says, over as many lines of `room` cells
/// as it needs.
fn in_full(place: &Place, room: u16) -> Text<'static> {
    let lines = wrapped(std::slice::from_ref(&place.label), room);
    Text::from(lines.into_iter().map(Line::raw).collect::<Vec<_>>())
}

/// One row, in `room` cells.
fn spawn_row(commands: &mut Commands, place: &Place, room: u16) -> Entity {
    let item = list_item(labelled(place, room));
    let Some(at) = place.at else {
        return commands
            .spawn((item, ListItemText(in_full(place, room))))
            .id();
    };
    commands
        .spawn((
            item,
            ContentsRow {
                chapter: place.chapter,
                offset: at,
            },
        ))
        .id()
}

/// Puts the list away, leaving the reading where it was.
pub fn close_contents(_: In<Args>, mut contents: Contents) -> Outcome {
    contents.close();
    Outcome::Done
}

/// One line of the list: what it is called, and where it points - which
/// is nowhere for the line that says there is nowhere to go.
struct Place {
    label: String,
    chapter: usize,
    at: Option<usize>,
}

/// The book's places: its own table of contents, or its chapters where it
/// carries none, since a book is navigable either way - unless it has one
/// chapter and nothing else, which the list says rather than listing it.
fn places(opened: &Opened) -> Vec<Place> {
    if !opened.contents().is_empty() {
        return opened
            .contents()
            .iter()
            .map(|entry| Place {
                label: format!("{}{}", INDENT.repeat(entry.depth), entry.label),
                chapter: entry.chapter,
                at: Some(entry.offset),
            })
            .collect();
    }
    if opened.count() <= 1 {
        return vec![Place {
            label: t!("contents.none").into_owned(),
            chapter: 0,
            at: None,
        }];
    }
    (0..opened.count())
        .map(|chapter| Place {
            label: opened.chapter_title(chapter).into_owned(),
            chapter,
            at: Some(0),
        })
        .collect()
}

/// Opens what a row names, and puts the list away: by Enter, or by a
/// second click on the row the first one put the cursor on. A row naming a
/// chapter's start returns to where that chapter was left.
fn jump_to_place(
    chosen: On<ValueChange<Entity>>,
    (rows, clicked): (Query<&ContentsRow>, Res<Clicked>),
    mut library: Library,
    mut contents: Contents,
) {
    let Ok(row) = rows.get(chosen.value) else {
        return;
    };
    if clicked.is_single() {
        return;
    }
    // A landing rather than a focus moved here: the system that settles a
    // new chapter resets it to the top, and a place mid-chapter must survive.
    let offset = match row.offset {
        0 => library.left_in(row.chapter),
        offset => offset,
    };
    library.open_place(row.chapter, offset);
    contents.close();
}

#[cfg(test)]
mod tests;

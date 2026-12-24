//! The message drawer: everything said this session, newest first, drawn
//! up from the foot of the page.

use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Commands, Component, Query, Ref, Res, With};
use bevy_ecs::system::{In, SystemParam};
use jiff::ZonedDateTime;
use plurimus::ratatui_core::text::{Line, Span};
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::common::command::{Args, Outcome};
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::pick_clicked;
use crate::ui::chrome::overlay::{
    BORDER, ListRows, ListTop, Pick, Standing, footed, rows_in_view, spawn_pick_list,
};
use crate::ui::chrome::theme::{Look, Theme};
use crate::ui::chrome::toast::{Kind, Said, Toasts};

/// Rows the drawer's list takes at most: a glance, not a screen.
const MOST_ROWS: u16 = 8;

/// How a time is written beside what was said then.
const CLOCK: &str = "%H:%M";

/// What separates a time from what was said.
const TIME_GAP: &str = "  ";

/// What marks a warning, ahead of what it says.
const WARNING_MARK: &str = "! ";

/// The drawer's root; its list is the child.
#[derive(Component, Debug, Default)]
pub struct DrawerRoot;

/// The list of what was said, its pick counted from the newest.
#[derive(Component, Debug)]
pub struct DrawerList;

/// Everything opening the drawer needs.
#[derive(SystemParam)]
pub struct Opening<'w, 's> {
    commands: Commands<'w, 's>,
    standing: Standing<'w, 's, DrawerRoot>,
}

/// Opens the drawer over whatever holds the keyboard.
pub fn open_drawer(_: In<Args>, toasts: Res<Toasts>, mut opening: Opening) -> Outcome {
    let said = toasts.journal().len();
    let listed = u16::try_from(said).unwrap_or(u16::MAX).clamp(1, MOST_ROWS);
    let commands = &mut opening.commands;
    let Some(inside) =
        opening
            .standing
            .open(commands, t!("drawer.title"), footed(listed + BORDER * 2))
    else {
        return Outcome::Done;
    };
    let list = (
        DrawerList,
        HoldsKeys(Holder::Messages),
        TakesKeys,
        Pick::first_of(said),
    );
    spawn_pick_list(commands, inside, list).observe(pick_clicked);
    Outcome::Done
}

/// Keeps the list showing what has been said, which goes on growing while
/// the drawer is open, building only the rows in view.
pub fn show_drawer(
    toasts: Res<Toasts>,
    look: Look,
    mut lists: Query<(&mut UiWidget, Ref<UiArea>, &mut ListTop, &mut Pick), With<DrawerList>>,
) {
    let Ok((mut widget, area, mut top, mut pick)) = lists.single_mut() else {
        return;
    };
    if !toasts.is_changed() && !look.is_changed() && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let said = toasts.journal();
    let over = pick.over(said.len());
    pick.set_if_neq(over);
    let height = fixed(*area).height;
    let theme = look.theme();
    let lines = rows_in_view(&mut top, *pick, height, theme.picked, |at| {
        line_for(&said[said.len() - 1 - at], &theme)
    });
    let empty = Line::styled(t!("drawer.empty"), theme.doc);
    *widget = ListRows::widget(lines, empty);
}

/// `at` on the reader's clock, as the drawer writes it.
fn clock(at: &ZonedDateTime) -> String {
    at.strftime(CLOCK).to_string()
}

/// One thing said, its time first and a warning marked.
fn line_for(said: &Said, theme: &Theme) -> Line<'static> {
    let mut spans = vec![Span::styled(
        format!("{}{TIME_GAP}", clock(&said.at)),
        theme.doc,
    )];
    let text = match said.kind {
        Kind::Info => Span::raw(said.text.clone()),
        Kind::Warning | Kind::Error => {
            spans.push(Span::styled(WARNING_MARK, theme.warning));
            Span::styled(said.text.clone(), theme.warning)
        }
    };
    spans.push(text);
    Line::from(spans)
}

#[cfg(test)]
mod tests;

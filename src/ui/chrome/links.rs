//! The pages the article being read links to, laid over it in the order it
//! names them, each with the site it is on: one opened is the next article.

use std::borrow::Cow;

use crate::client::article::host_of;
use crate::common::command::{Args, Outcome, book};
use crate::reader::{Book, Link};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Commands, Component, Query, Ref, Res, With};
use bevy_ecs::system::{In, SystemParam};
use plurimus::ratatui_core::text::Line;
use plurimus::ui::style::UiLabel;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::ui::book::fetch::Starting;
use crate::ui::book::opened::Opened;
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::{Taps, run_clicked};
use crate::ui::chrome::news::Saver;
use crate::ui::chrome::overlay::{
    ListRows, ListTop, Pick, Standing, columns, rows_in_view, shared, spawn_pick_list,
};
use crate::ui::chrome::theme::Look;

/// The overlay's root; its box is the child.
#[derive(Component, Debug, Default)]
pub struct LinksRoot;

/// The box, whose title counts the links.
#[derive(Component, Debug)]
pub struct LinksBox;

/// The list, its pick the link in hand.
#[derive(Component, Debug)]
pub struct LinksList;

/// Opens the list of the open article's links over the page, or says it
/// has none.
pub fn open_links(
    _: In<Args>,
    opened: Res<Opened>,
    mut standing: Standing<LinksRoot>,
    mut commands: Commands,
) -> Outcome {
    let count = opened.book().links.len();
    if count == 0 {
        return Outcome::refused(t!("links.none"));
    }
    let Some(inside) = standing.open(&mut commands, title(count), shared()) else {
        return Outcome::Done;
    };
    commands.entity(inside).insert(LinksBox);
    let list = (
        LinksList,
        HoldsKeys(Holder::Links),
        TakesKeys,
        Pick::first_of(count),
    );
    spawn_pick_list(&mut commands, inside, list)
        .observe(run_clicked(book::LINKS_READ.name, Taps::InHand));
    Outcome::Done
}

/// What opening the link in hand reaches.
#[derive(SystemParam)]
pub struct Following<'w, 's> {
    lists: Query<'w, 's, &'static Pick, With<LinksList>>,
    standing: Standing<'w, 's, LinksRoot>,
    starting: Starting<'w, 's>,
    commands: Commands<'w, 's>,
}

/// Opens the link in hand as the next article - from its copy at once,
/// else by fetching it - and puts the list away.
pub fn read_link(_: In<Args>, mut following: Following) -> Outcome {
    let book = following.starting.book();
    let Some(url) = picked(&following.lists, book).map(|link| link.url.clone()) else {
        return Outcome::Done;
    };
    let started = following.starting.start(&url, None);
    if started == Outcome::Done {
        following.standing.close(&mut following.commands);
    }
    started
}

/// Saves the link in hand for later, as `l` does a news item.
pub fn save_link(
    _: In<Args>,
    lists: Query<&Pick, With<LinksList>>,
    opened: Res<Opened>,
    mut saver: Saver,
) -> Outcome {
    let Some(link) = picked(&lists, opened.book()) else {
        return Outcome::Done;
    };
    saver.save_page(link.url.clone(), &link.text, None)
}

/// The link the list's pick is on, among `book`'s.
fn picked<'b>(lists: &Query<&Pick, With<LinksList>>, book: &'b Book) -> Option<&'b Link> {
    let pick = lists.iter().next()?;
    book.links.get(pick.at())
}

/// The box's title, counting the links.
fn title(count: usize) -> Cow<'static, str> {
    t!("links.title", count = count)
}

/// Keeps the list showing the open article's links.
pub fn show_links(
    opened: Res<Opened>,
    look: Look,
    mut lists: Query<(&mut UiWidget, Ref<UiArea>, &mut ListTop, &mut Pick), With<LinksList>>,
    mut boxes: Query<&mut UiLabel, With<LinksBox>>,
) {
    let Ok((mut widget, area, mut top, mut pick)) = lists.single_mut() else {
        return;
    };
    let is_changed =
        opened.is_changed() || look.is_changed() || pick.is_changed() || area.is_changed();
    if !is_changed {
        return;
    }
    let links = &opened.book().links;
    let kept = pick.over(links.len());
    pick.set_if_neq(kept);
    let area = fixed(*area);
    let theme = look.theme();
    let drawn = rows_in_view(&mut top, *pick, area.height, theme.picked, |at| {
        Line::raw(row(&links[at], area.width))
    });
    *widget = ListRows::widget(drawn, Line::raw(t!("links.none")));
    if opened.is_changed() {
        for mut boxed in &mut boxes {
            boxed.0 = Line::raw(title(links.len()));
        }
    }
}

/// A link's row: its text, and at the right the site it is on.
fn row(link: &Link, width: u16) -> String {
    let site = host_of(&link.url).unwrap_or_default();
    columns("", &link.text, &site, width)
}

#[cfg(test)]
mod tests;

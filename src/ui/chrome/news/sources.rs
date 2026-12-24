//! The feeds followed, the settings overlay's Sources tab: each one's
//! address, or why its last fetch failed, and when it was last fetched, and
//! taking one off. Taking an article saved for later off the news's own list
//! is here too.

use std::borrow::Cow;
use std::time::SystemTime;

use crate::client::news::Saved;
use crate::common::command::{Args, Outcome};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{
    Added, Commands, Component, Entity, Mut, Query, Ref, Res, ResMut, With, World,
};
use bevy_ecs::system::In;
use jiff::Timestamp;
use plurimus::ratatui_core::text::Line;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use super::NewsList;
use super::later::ReadLater;
use super::reach::NewsReach;
use super::rows::{Row, row_at};
use super::state::{News, Source};
use crate::ui::chrome::ago::ago;
use crate::ui::chrome::confirm::Confirm;
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::pick_clicked;
use crate::ui::chrome::overlay::{
    GAP, ListRows, ListTop, Pick, columns, rows_in_view, spawn_pick_list,
};
use crate::ui::chrome::theme::Look;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::Jobs;
use crate::ui::settings::Preferences;
use crate::ui::text::{clipped_end, padded};

/// The list of feeds, its pick the row in hand.
#[derive(Component, Debug)]
pub struct SourcesList;

/// Spawns the list in `inside`, `listed` rows long.
pub fn spawn_sources(commands: &mut Commands, inside: Entity, listed: usize) {
    let list = (
        SourcesList,
        HoldsKeys(Holder::Sources),
        TakesKeys,
        Pick::first_of(listed),
    );
    spawn_pick_list(commands, inside, list).observe(pick_clicked);
}

/// Takes up the feeds as they were last kept when the list first stands,
/// so each says why its last fetch failed: the news does the same when it
/// opens, and does it once.
pub fn load_sources(
    added: Query<(), Added<SourcesList>>,
    mut news: ResMut<News>,
    reach: Res<NewsReach>,
    preferences: Res<Preferences>,
) {
    if added.is_empty() || news.is_loaded() {
        return;
    }
    news.load(&preferences.settings().feeds, &reach, Timestamp::now());
}

/// One feed: its name in the first third of the row, then its address, or
/// why its last fetch failed, and at the right how long before `now` one
/// last succeeded.
fn source_row(source: &Source, now: SystemTime, width: u16) -> String {
    let said = match &source.failure {
        Some(why) => t!("news.source.failed", why = why).into_owned(),
        None => source.feed.url.clone(),
    };
    let name_cols = width / 3;
    let name = padded(&clipped_end(&source.feed.name, name_cols), name_cols);
    let fetched = source.fetched_at.map_or(Cow::Borrowed(""), |at| {
        ago(now.duration_since(at).unwrap_or_default())
    });
    columns("", &format!("{name}{GAP}{said}"), &fetched, width)
}

/// Keeps the list showing the feeds as they stand.
pub fn show_sources(
    news: Res<News>,
    look: Look,
    mut lists: Query<(&mut UiWidget, Ref<UiArea>, &mut ListTop, &mut Pick), With<SourcesList>>,
) {
    let Ok((mut widget, area, mut top, mut pick)) = lists.single_mut() else {
        return;
    };
    if !news.is_changed() && !look.is_changed() && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let sources = news.sources();
    pick.set_if_neq(pick.over(sources.len()));
    let area = fixed(*area);
    let picked = look.theme().picked;
    let now = SystemTime::now();
    let lines = rows_in_view(&mut top, *pick, area.height, picked, |at| {
        Line::raw(source_row(&sources[at], now, area.width))
    });
    *widget = ListRows::widget(lines, Line::raw(t!("news.sources-none")));
}

/// Asks before taking the feed in hand off the ones followed.
pub fn remove_feed(
    _: In<Args>,
    news: Res<News>,
    lists: Query<&Pick, With<SourcesList>>,
    mut confirm: ResMut<Confirm>,
) -> Outcome {
    let source = (lists.iter().next()).and_then(|pick| news.sources().get(pick.at()));
    if let Some(source) = source {
        ask_unfollow(&mut confirm, source);
    }
    Outcome::Done
}

/// Asks before taking the saved article in hand off the ones saved for
/// later. A feed's item is the feed's to list, and is not taken off.
pub fn remove_in_news(
    _: In<Args>,
    news: Res<News>,
    later: Res<ReadLater>,
    lists: Query<&Pick, With<NewsList>>,
    mut confirm: ResMut<Confirm>,
) -> Outcome {
    let Some(at) = lists.iter().next().map(|pick| pick.at()) else {
        return Outcome::Done;
    };
    match row_at(&news, &later, at) {
        Some(Row::Saved(saved)) => ask_unsave(&mut confirm, saved),
        Some(Row::Item(..)) => return Outcome::refused(t!("news.remove-what")),
        None => {}
    }
    Outcome::Done
}

/// Asks before taking `saved` off the articles saved for later; its copy
/// stays, among the books read before.
fn ask_unsave(confirm: &mut Confirm, saved: &Saved) {
    let (title, url) = (saved.title.clone(), saved.url.clone());
    confirm.ask_destructive(
        t!("confirm.remove-later.title"),
        t!("confirm.remove-later.message", title = title),
        t!("confirm.remove-later.primary"),
        move |world: &mut World| {
            let removed = world.resource_scope(|world, mut later: Mut<ReadLater>| {
                later.remove(&url, &mut world.resource_mut::<Jobs>())
            });
            let mut toasts = world.resource_mut::<Toasts>();
            match removed {
                Ok(()) => toasts.say(t!("later.removed", title = title)),
                Err(why) => toasts.warn(why),
            }
        },
    );
}

/// Asks before taking `source` off the feeds followed.
fn ask_unfollow(confirm: &mut Confirm, source: &Source) {
    let (name, url) = (source.feed.name.clone(), source.feed.url.clone());
    confirm.ask_destructive(
        t!("confirm.remove-feed.title"),
        t!("confirm.remove-feed.message", name = name),
        t!("confirm.remove-feed.primary"),
        move |world: &mut World| {
            let mut feeds = world.resource::<Preferences>().settings().feeds.clone();
            feeds.retain(|feed| feed.url != url);
            let written = world.resource_mut::<Preferences>().refeed(feeds);
            world.resource_mut::<News>().remove(&url);
            let mut toasts = world.resource_mut::<Toasts>();
            match written {
                Ok(()) => toasts.say(t!("news.removed", name = name)),
                Err(why) => toasts.warn(why),
            }
        },
    );
}

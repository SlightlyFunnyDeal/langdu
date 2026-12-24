//! The news, laid over the page: every followed feed's latest items in one
//! list, newest first, an item not yet opened marked, narrowed to one
//! source on a key. The feeds themselves are the settings overlay's
//! Sources tab.

use std::borrow::Cow;

use bevy_app::{App, Startup, Update};

use crate::common::command::{Args, Outcome, book};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{Commands, Component, Local, Query, Ref, Res, ResMut, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{In, SystemParam};
use jiff::Timestamp;
use plurimus::ratatui_core::text::Line;
use plurimus::ui::style::UiLabel;
use plurimus::widget::{UiArea, UiWidget};
use rust_i18n::t;

use crate::ui::book::fetch::{Fallback, Starting};
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::layout::fixed;
use crate::ui::chrome::mouse::{Taps, run_clicked};
use crate::ui::chrome::overlay::{
    ListRows, ListTop, Pick, Standing, rows_in_view, shared, spawn_pick_list,
};
use crate::ui::chrome::theme::Look;
use crate::ui::queue::jobs::Jobs;
use crate::ui::queue::tasks::Tasks;
use crate::ui::settings::Preferences;
use crate::ui::voice::cache::ClipCache;

mod adding;
mod fetching;
mod held;
mod later;
mod reach;
mod rows;
mod saving;
mod sources;
mod state;

pub use adding::{open_add, settle_add};
pub use fetching::{NewsFetch, settle_news};
#[cfg(test)]
pub use later::Preparing;
pub use later::ReadLater;
pub use reach::NewsReach;
pub use saving::{Saver, Saving, save_later};
pub use sources::{load_sources, remove_feed, remove_in_news, show_sources, spawn_sources};
pub use state::News;

use fetching::start_fetch;
use held::Held;
use rows::{Drawn, Row, row_at, rows_len};

/// What stands between the parts of a title, and a source and its age.
const SEPARATOR: &str = " · ";

/// What the news holds from the start: the feeds' list, loaded the first
/// time it is opened, and the articles saved for later, read at once so
/// those still wanting a voice are queued, with the saves under way.
pub fn add_news(app: &mut App) {
    app.init_resource::<News>();
    app.init_resource::<ReadLater>();
    app.init_resource::<saving::Saving>();
    app.add_systems(Startup, later::load_later);
    // Chained, so that what wants a voice is judged by the text just taken up.
    app.add_systems(
        Update,
        (
            saving::settle_saves,
            later::track_opened,
            later::renew_saved,
            later::hide_saved,
        )
            .chain(),
    );
}

/// The overlay's root; its box is the child.
#[derive(Component, Debug, Default)]
pub struct NewsRoot;

/// The box, whose title names what the list shows.
#[derive(Component, Debug)]
pub struct NewsBox;

/// The list, its pick the row in hand.
#[derive(Component, Debug)]
pub struct NewsList;

/// What opening the news reaches.
#[derive(SystemParam)]
pub struct Opening<'w, 's> {
    standing: Standing<'w, 's, NewsRoot>,
    news: ResMut<'w, News>,
    later: Res<'w, ReadLater>,
    reach: Res<'w, NewsReach>,
    preferences: Res<'w, Preferences>,
    fetching: Option<Res<'w, NewsFetch>>,
    commands: Commands<'w, 's>,
}

/// Opens the news over whatever holds the keyboard, as the feeds last
/// listed it: they are fetched again only when asked.
pub fn open_news(_: In<Args>, mut opening: Opening) -> Outcome {
    let feeds = &opening.preferences.settings().feeds;
    opening.news.load(feeds, &opening.reach, Timestamp::now());
    let is_fetching = opening.fetching.is_some();
    let commands = &mut opening.commands;
    let title = title(&opening.news, is_fetching);
    let Some(inside) = opening.standing.open(commands, title, shared()) else {
        return Outcome::Done;
    };
    commands.entity(inside).insert(NewsBox);
    let list = (
        NewsList,
        HoldsKeys(Holder::News),
        TakesKeys,
        Pick::first_of(rows_len(&opening.news, &opening.later)),
        Held::default(),
    );
    spawn_pick_list(commands, inside, list)
        .observe(run_clicked(book::NEWS_READ.name, Taps::InHand));
    Outcome::Done
}

/// Fetches every feed now, unless a fetch is under way.
pub fn refresh_news(
    _: In<Args>,
    mut news: ResMut<News>,
    reach: Res<NewsReach>,
    (fetching, mut tasks): (Option<Res<NewsFetch>>, ResMut<Tasks>),
    mut commands: Commands,
) -> Outcome {
    match start_fetch(
        &mut news,
        &reach,
        fetching.is_some(),
        &mut tasks,
        &mut commands,
    ) {
        Ok(()) => Outcome::Done,
        Err(why) => Outcome::refused(why),
    }
}

/// Narrows the list to the next source, and from the last back to all.
pub fn step_source(_: In<Args>, mut news: ResMut<News>) -> Outcome {
    news.step_filter();
    Outcome::Done
}

/// What opening the item in hand reaches.
#[derive(SystemParam)]
pub struct Reading<'w, 's> {
    news: ResMut<'w, News>,
    later: Res<'w, ReadLater>,
    lists: Query<'w, 's, &'static Pick, With<NewsList>>,
    standing: Standing<'w, 's, NewsRoot>,
    starting: Starting<'w, 's>,
    commands: Commands<'w, 's>,
}

/// Opens the item in hand as an article, remembering it as opened, and
/// puts the news away.
pub fn read_item(_: In<Args>, mut reading: Reading) -> Outcome {
    let Some(pick) = reading.lists.iter().next() else {
        return Outcome::Done;
    };
    let item = match row_at(&reading.news, &reading.later, pick.at()) {
        Some(Row::Item(_, item)) => item,
        Some(Row::Saved(saved)) => {
            let url = saved.url.clone();
            return read_saved(&mut reading, &url);
        }
        None => return Outcome::Done,
    };
    let (id, link) = (item.id.clone(), item.link.clone());
    let started = reading.starting.start(&link, Fallback::of(item));
    if started != Outcome::Done {
        return started;
    }
    if let Err(why) = reading.news.mark_seen(&id, Timestamp::now()) {
        reading.starting.toasts.warn(why);
    }
    reading.standing.close(&mut reading.commands);
    Outcome::Done
}

/// Opens the article saved from `url` - from its copy at once, else by
/// fetching it - remembering it as opened, and puts the news away.
fn read_saved(reading: &mut Reading, url: &str) -> Outcome {
    let started = reading.starting.start(url, None);
    if started == Outcome::Done {
        // Its feed's item is hidden, and would come back as not yet opened.
        if let Err(why) = reading.news.mark_read(url, Timestamp::now()) {
            reading.starting.toasts.warn(why);
        }
        reading.standing.close(&mut reading.commands);
    }
    started
}

/// The box's title: the news, the source it is narrowed to, and whether a
/// fetch is under way.
fn title(news: &News, is_fetching: bool) -> Cow<'static, str> {
    let shown = (news.filter()).map(|source| Cow::Owned(source.feed.name.clone()));
    let parts = [
        Some(t!("news.title")),
        shown,
        is_fetching.then(|| t!("news.fetching")),
    ];
    let parts: Vec<Cow<'static, str>> = parts.into_iter().flatten().collect();
    Cow::Owned(format!("{} ", parts.join(SEPARATOR)))
}

/// What the list is drawn from.
#[derive(SystemParam)]
pub struct Listed<'w> {
    news: Res<'w, News>,
    later: Res<'w, ReadLater>,
    clips: Res<'w, ClipCache>,
    jobs: Res<'w, Jobs>,
    fetching: Option<Res<'w, NewsFetch>>,
    look: Look<'w>,
}

impl Listed<'_> {
    /// Whether anything the list is drawn from changed.
    fn is_changed(&self) -> bool {
        self.news.is_changed()
            || self.later.is_changed()
            || ((self.clips.is_changed() || self.jobs.is_changed())
                && !self.later.items().is_empty())
            || self.look.is_changed()
    }

    /// The row at `at`, `width` cells wide, and whether it is drawn quieter.
    fn row(&self, at: usize, now: Timestamp, width: u16) -> (String, bool) {
        let drawn = Drawn {
            news: &self.news,
            later: &self.later,
            clips: &self.clips,
            jobs: &self.jobs,
            now,
            width,
        };
        drawn.line(at)
    }
}

/// Keeps the list showing the news as it stands.
pub fn show_news(
    listed: Listed,
    mut lists: Query<
        (
            &mut UiWidget,
            Ref<UiArea>,
            &mut ListTop,
            &mut Pick,
            &mut Held,
        ),
        With<NewsList>,
    >,
    mut boxes: Query<&mut UiLabel, With<NewsBox>>,
    mut was_fetching: Local<bool>,
) {
    let Ok((mut widget, area, mut top, mut pick, mut held)) = lists.single_mut() else {
        return;
    };
    let is_fetching = listed.fetching.is_some();
    let is_fetch_changed = is_fetching != *was_fetching;
    *was_fetching = is_fetching;
    let is_news_changed = listed.is_changed() || is_fetch_changed;
    if !is_news_changed && !pick.is_changed() && !area.is_changed() {
        return;
    }
    let kept = held.follow(&listed.news, &listed.later, *pick);
    *held = Held::of(&listed.news, &listed.later, kept);
    pick.set_if_neq(kept);
    let area = fixed(*area);
    let theme = listed.look.theme();
    let now = Timestamp::now();
    let lines = rows_in_view(&mut top, kept, area.height, theme.picked, |at| {
        let (text, is_quiet) = listed.row(at, now, area.width);
        let line = Line::raw(text);
        if is_quiet && at != kept.at() {
            line.patch_style(theme.doc)
        } else {
            line
        }
    });
    *widget = ListRows::widget(lines, Line::raw(empty_said(is_fetching)));
    if is_news_changed {
        let label = Line::raw(title(&listed.news, is_fetching));
        for mut boxed in &mut boxes {
            boxed.0 = label.clone();
        }
    }
}

/// What an empty list says: that the feeds are being fetched, or how to.
fn empty_said(is_fetching: bool) -> Cow<'static, str> {
    if is_fetching {
        t!("news.fetching")
    } else {
        t!("news.none")
    }
}

#[cfg(test)]
mod tests;

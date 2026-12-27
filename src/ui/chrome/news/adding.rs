//! The box a feed is added in, over the news: an address typed, the feed it
//! names found on a thread, and followed from then on.

use crate::client::article::is_url;
use crate::client::news::{Feed, Listing, discover};
use crate::common::command::{Args, Outcome};
use bevy_ecs::prelude::{Commands, Component, On, Res, ResMut, Resource};
use bevy_ecs::system::{In, SystemParam};
use plurimus::text::Submit;
use rust_i18n::t;

use super::reach::NewsReach;
use crate::ui::book::fetch::interrupted;

use super::state::News;
use crate::ui::chrome::form::{FORM_COLS, placeholder, spawn_labelled_field};
use crate::ui::chrome::keys::{Holder, HoldsKeys, TakesKeys};
use crate::ui::chrome::overlay::{Standing, centred};
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::{Answer, Heard, TaskKind, TaskStatus, Tasks};
use crate::ui::settings::Preferences;

/// The box's rows: the field, between its borders.
const ADD_ROWS: u16 = 3;

/// The box's root.
#[derive(Component, Debug, Default)]
pub struct NewsAddRoot;

/// The field an address is typed into.
#[derive(Component, Debug)]
pub struct AddField;

/// A feed being found, and listed on the jobs while it is, until its
/// thread is heard from or its row is cancelled.
#[derive(Resource)]
pub struct FeedAdding {
    /// The address typed, which a failure is said with.
    url: String,
    answer: Answer<Result<(Feed, Listing), String>>,
}

#[cfg(test)]
impl FeedAdding {
    /// A feed at `url` being found, listed in `tasks`, answered by whatever
    /// the returned end sends, which is what the thread would have done.
    pub fn standing(
        url: &str,
        tasks: &mut Tasks,
    ) -> (
        Self,
        std::sync::mpsc::Sender<Result<(Feed, Listing), String>>,
    ) {
        let task = tasks.start(TaskKind::Follow {
            url: url.to_owned(),
        });
        let (answer, says) = Answer::standing(task);
        let adding = Self {
            url: url.to_owned(),
            answer,
        };
        (adding, says)
    }
}

/// Opens the box over the news.
pub fn open_add(
    _: In<Args>,
    mut standing: Standing<NewsAddRoot>,
    mut commands: Commands,
) -> Outcome {
    let placement = centred(FORM_COLS, ADD_ROWS);
    let Some(inside) = standing.open(&mut commands, t!("news.add.title"), placement) else {
        return Outcome::Done;
    };
    commands.entity(inside).insert(HoldsKeys(Holder::NewsAdd));
    spawn_labelled_field(&mut commands, inside, &t!("news.add.field"))
        .insert((AddField, TakesKeys, placeholder(&t!("form.address.hint"))))
        .observe(add_submitted);
    Outcome::Done
}

/// What an address typed reaches.
#[derive(SystemParam)]
pub struct Adding<'w, 's> {
    running: Option<Res<'w, FeedAdding>>,
    preferences: Res<'w, Preferences>,
    reach: Res<'w, NewsReach>,
    tasks: ResMut<'w, Tasks>,
    standing: Standing<'w, 's, NewsAddRoot>,
    toasts: ResMut<'w, Toasts>,
    commands: Commands<'w, 's>,
}

impl Adding<'_, '_> {
    /// Why `url` cannot be added now, if it cannot.
    fn refusal(&self, url: &str) -> Option<String> {
        if !is_url(url) {
            return Some(t!("fetch.not-a-url").into_owned());
        }
        if self.running.is_some() {
            return Some(t!("news.add.running").into_owned());
        }
        followed(&self.preferences, url)
            .map(|name| t!("news.add.followed", name = name).into_owned())
    }
}

/// The name of the feed at `url`, if it is followed already.
fn followed<'a>(preferences: &'a Preferences, url: &str) -> Option<&'a str> {
    preferences
        .settings()
        .feeds
        .iter()
        .find(|feed| feed.url == url)
        .map(|feed| feed.name.as_str())
}

/// Starts finding the feed the address names and closes the box, or says
/// why not and leaves it standing.
fn add_submitted(submitted: On<Submit>, mut adding: Adding) {
    let url = submitted.value.trim().to_owned();
    if let Some(why) = adding.refusal(&url) {
        adding.toasts.warn(why);
        return;
    }
    let task = adding.tasks.start(TaskKind::Follow { url: url.clone() });
    let web = adding.reach.web().clone();
    let finding = url.clone();
    let found = async move { discover(&web, &finding).await };
    let spawned = Answer::spawn_async("langdu-feed", task, found);
    let Ok(answer) = spawned else {
        adding.tasks.end(task, TaskStatus::Failed);
        adding.toasts.warn(t!("news.no-thread"));
        return;
    };
    adding.commands.insert_resource(FeedAdding { url, answer });
    adding.toasts.say(t!("news.add.finding"));
    adding.standing.close(&mut adding.commands);
}

/// Follows the feed found once its thread has answered, or says why not;
/// a cancelled one is let go of, and follows nothing.
pub fn settle_add(
    adding: Option<Res<FeedAdding>>,
    mut tasks: ResMut<Tasks>,
    (mut preferences, mut news): (ResMut<Preferences>, ResMut<News>),
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) {
    let Some(adding) = adding else {
        return;
    };
    let ended = match adding.answer.heard(&tasks) {
        Heard::Waiting => return,
        Heard::Cancelled => {
            commands.remove_resource::<FeedAdding>();
            return;
        }
        Heard::Answered(Ok((feed, listing))) => {
            if follow(feed, listing, &mut preferences, &mut news, &mut toasts) {
                TaskStatus::Done
            } else {
                TaskStatus::Failed
            }
        }
        Heard::Answered(Err(why)) => {
            toasts.warn(t!("news.add.failed", url = adding.url, why = why));
            TaskStatus::Failed
        }
        Heard::Lost => {
            toasts.warn(interrupted());
            TaskStatus::Failed
        }
    };
    tasks.end(adding.answer.task(), ended);
    commands.remove_resource::<FeedAdding>();
}

/// Lists `feed` last among the ones followed, with what it lists already,
/// answering whether it was followed: one followed already is not.
fn follow(
    feed: Feed,
    listing: Listing,
    preferences: &mut Preferences,
    news: &mut News,
    toasts: &mut Toasts,
) -> bool {
    if let Some(name) = followed(preferences, &feed.url) {
        toasts.warn(t!("news.add.followed", name = name));
        return false;
    }
    let name = feed.name.clone();
    let feed_followed = feed.clone();
    let mut feeds = preferences.settings().feeds.clone();
    feeds.push(feed);
    let written = preferences.refeed(feeds);
    news.add(feed_followed, listing.items);
    match written {
        Ok(()) => toasts.say(t!("news.add.followed-now", name = name)),
        Err(why) => toasts.warn(why),
    }
    true
}

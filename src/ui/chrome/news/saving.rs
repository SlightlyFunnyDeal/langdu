//! Saving an article for later: at once where its copy is kept, else
//! fetched without being opened, one save at a time and the rest waiting
//! their turn - so a reader can press `l` down the news and walk away.

use std::collections::VecDeque;

use crate::client::open::{PageSource, page_named};
use crate::common::command::{Args, Outcome};
use crate::reader::Book;
use bevy_ecs::prelude::{Query, Res, ResMut, Resource, With};
use bevy_ecs::system::{In, SystemParam};
use jiff::Timestamp;
use rust_i18n::t;

use super::NewsList;
use super::later::{Preparing, ReadLater};
use super::reach::NewsReach;
use super::rows::{Row, row_at};
use super::state::News;
use crate::ui::book::fetch::{Fallback, PageFetch, interrupted};
use crate::ui::book::kept::Copies;
use crate::ui::book::opened::Opened;
use crate::ui::book::position::Bookmarks;
use crate::ui::chrome::overlay::Pick;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::jobs::JobKind;
use crate::ui::queue::tasks::{Heard, TaskStatus, Tasks};
use crate::ui::settings::Preferences;

/// A page waiting its turn to be fetched and saved, with the text its feed
/// carried should it not read.
struct Waiting {
    url: String,
    fallback: Option<Fallback>,
}

/// The saves under way: the one being fetched, and those waiting behind it.
#[derive(Resource, Default)]
pub struct Saving {
    waiting: VecDeque<Waiting>,
    running: Option<PageFetch>,
}

impl Saving {
    fn is_saving(&self, url: &str) -> bool {
        self.running
            .as_ref()
            .is_some_and(|saving| saving.url == url)
            || self.waiting.iter().any(|waiting| waiting.url == url)
    }

    fn len(&self) -> usize {
        self.waiting.len() + usize::from(self.running.is_some())
    }

    /// How many saves wait behind the one being fetched.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// What saving an article reaches.
#[derive(SystemParam)]
pub struct Saver<'w, 's> {
    news: Res<'w, News>,
    lists: Query<'w, 's, &'static Pick, With<NewsList>>,
    opened: Res<'w, Opened>,
    bookmarks: Res<'w, Bookmarks>,
    copies: Res<'w, Copies>,
    later: ResMut<'w, ReadLater>,
    preparing: Preparing<'w>,
    saving: ResMut<'w, Saving>,
    toasts: ResMut<'w, Toasts>,
}

/// Saves the item in hand in the news, or else the article being read.
pub fn save_later(_: In<Args>, mut saver: Saver) -> Outcome {
    match saver.lists.iter().next().map(|pick| pick.at()) {
        Some(row) => saver.save_item(row),
        None => saver.save_open(),
    }
}

impl Saver<'_, '_> {
    /// Saves the article being read, which is kept already.
    fn save_open(&mut self) -> Outcome {
        let origin = self.bookmarks.origin().and_then(page_named);
        let Some(url) = origin.map(str::to_owned) else {
            return Outcome::refused(t!("later.not-an-article"));
        };
        if self.later.holds(&url) {
            return self.again(&url);
        }
        let title = self.opened.book().title.clone();
        let saved = self.later.save(
            &url,
            self.opened.book(),
            &mut self.preparing,
            Timestamp::now(),
        );
        self.said(saved, &title);
        Outcome::Done
    }

    fn save_item(&mut self, row: usize) -> Outcome {
        let item = match row_at(&self.news, &self.later, row) {
            Some(Row::Item(_, item)) => item,
            Some(Row::Saved(saved)) => {
                let url = saved.url.clone();
                return self.again(&url);
            }
            None => return Outcome::Done,
        };
        let (url, title, fallback) = (item.link.clone(), item.title.clone(), Fallback::of(item));
        self.save_page(url, &title, fallback)
    }

    /// Saves the page at `url`, headlined `title`: at once where its copy
    /// is kept, else behind the saves already waiting, reading `fallback`
    /// should it not be readable.
    pub(crate) fn save_page(
        &mut self,
        url: String,
        title: &str,
        fallback: Option<Fallback>,
    ) -> Outcome {
        if self.later.holds(&url) {
            return self.again(&url);
        }
        if self.saving.is_saving(&url) {
            return Outcome::refused(t!("later.already"));
        }
        if let Some(Ok(book)) = self.copies.open(&url) {
            let saved = self
                .later
                .save(&url, &book, &mut self.preparing, Timestamp::now());
            self.said(saved, &book.title);
            return Outcome::Done;
        }
        self.saving.waiting.push_back(Waiting { url, fallback });
        let count = self.saving.len();
        self.toasts
            .say(t!("later.waiting", title = title, count = count));
        Outcome::Done
    }

    /// What `l` does over the article saved from `url` already: queues
    /// whatever it is short of and has no job for, and says it is saved
    /// where that is nothing.
    fn again(&mut self, url: &str) -> Outcome {
        let said = match self.later.prepare_again(url, &mut self.preparing) {
            Some((JobKind::Speak, title)) => t!("later.requeued", title = title),
            Some((JobKind::Translate, title)) => t!("later.translation-queued", title = title),
            None => return Outcome::refused(t!("later.already")),
        };
        self.toasts.say(said);
        Outcome::Done
    }

    fn said(&mut self, saved: Result<(), String>, title: &str) {
        match saved {
            Ok(()) => self.toasts.say(t!("later.saved", title = title)),
            Err(why) => self.toasts.warn(why),
        }
    }
}

/// What settling the saves reaches.
#[derive(SystemParam)]
pub struct Settling<'w> {
    saving: ResMut<'w, Saving>,
    later: ResMut<'w, ReadLater>,
    preparing: Preparing<'w>,
    tasks: ResMut<'w, Tasks>,
    copies: Res<'w, Copies>,
    reach: Res<'w, NewsReach>,
    preferences: Res<'w, Preferences>,
    toasts: ResMut<'w, Toasts>,
}

/// Saves the page fetched once its thread has answered, without opening
/// it, then starts fetching the next save waiting.
pub fn settle_saves(mut settling: Settling) {
    settling.settle_running();
    settling.start_next();
}

impl Settling<'_> {
    fn settle_running(&mut self) {
        let Some(running) = &self.saving.running else {
            return;
        };
        let fetched = match running.heard(&self.tasks) {
            Heard::Waiting => return,
            Heard::Cancelled => None,
            Heard::Answered(fetched) => Some(fetched.map_err(Some)),
            Heard::Lost => Some(Err(None)),
        };
        let Some(running) = self.saving.running.take() else {
            return;
        };
        if let Some(fetched) = fetched {
            let ended = self.saved(&running, fetched);
            self.tasks.end(running.task(), ended);
        }
    }

    /// Saves what fetching `running` came to, answering how its task ended.
    fn saved(&mut self, running: &PageFetch, fetched: Result<Book, Option<String>>) -> TaskStatus {
        let read = match fetched {
            Ok(book) => Ok((book, None)),
            Err(why) => running
                .fed(&self.copies, why)
                .map(|(book, why)| (book, Some(why))),
        };
        let (book, why) = match read {
            Ok(read) => read,
            Err(why) => {
                let reason = why.unwrap_or_else(interrupted);
                self.toasts.warn(t!("later.failed", reason = reason));
                return TaskStatus::Failed;
            }
        };
        let saved = self
            .later
            .save(&running.url, &book, &mut self.preparing, Timestamp::now());
        match (saved, why) {
            (Err(why), _) => self.toasts.warn(why),
            (Ok(()), None) => self.toasts.say(t!("later.saved", title = book.title)),
            (Ok(()), Some(reason)) => {
                (self.toasts).warn(t!("later.from-feed", title = book.title, reason = reason));
            }
        }
        TaskStatus::Done
    }

    fn start_next(&mut self) {
        if self.saving.running.is_some() {
            return;
        }
        let Some(next) = self.saving.waiting.pop_front() else {
            return;
        };
        let source = PageSource {
            web: self.reach.web().clone(),
            kept: self.copies.as_kept().cloned(),
            has_pictures: self.preferences.settings().pictures,
        };
        match PageFetch::start(next.url, next.fallback, source, &mut self.tasks) {
            Ok(page) => self.saving.running = Some(page),
            Err(why) => self.toasts.warn(why),
        }
    }
}

#[cfg(test)]
mod tests;

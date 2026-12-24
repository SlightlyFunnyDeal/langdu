//! The news as it stands: each feed followed, what it lists, which items
//! were opened, and what the list shows.

use std::collections::HashSet;
use std::time::SystemTime;

use crate::client::news::{Feed, Item, Listing, Seen, listed, parse};
use bevy_ecs::prelude::Resource;
use jiff::Timestamp;

use super::reach::NewsReach;

/// One feed followed, and what it last listed.
#[derive(Debug)]
pub struct Source {
    /// The feed.
    pub feed: Feed,
    /// Every item it last listed.
    pub items: Vec<Item>,
    /// Why its last fetch failed, until one succeeds.
    pub failure: Option<String>,
    /// When its last fetch that succeeded did, if one is known of.
    pub fetched_at: Option<SystemTime>,
}

impl Source {
    const fn of(feed: Feed, items: Vec<Item>, fetched_at: Option<SystemTime>) -> Self {
        Self {
            feed,
            items,
            failure: None,
            fetched_at,
        }
    }
}

/// The news, loaded the first time it is opened.
#[derive(Resource, Debug, Default)]
pub struct News {
    sources: Vec<Source>,
    seen: Seen,
    filter: Option<usize>,
    /// The pages saved for later, whose items the whole list leaves out: it
    /// leads with a row for each already.
    hidden: HashSet<String>,
    /// What the list shows, as each item's source and place among its
    /// items, newest first.
    shown: Vec<(usize, usize)>,
    is_loaded: bool,
}

impl News {
    /// Whether the feeds have been taken up.
    pub const fn is_loaded(&self) -> bool {
        self.is_loaded
    }

    /// Takes up `feeds` and what is kept of them - each one's last body
    /// and the items opened - unless it already has.
    pub fn load(&mut self, feeds: &[Feed], reach: &NewsReach, now: Timestamp) {
        if self.is_loaded {
            return;
        }
        self.is_loaded = true;
        self.seen = reach
            .seen
            .as_deref()
            .map(|file| Seen::read(file, now))
            .unwrap_or_default();
        self.sources = feeds
            .iter()
            .map(|feed| {
                let bodies = reach.bodies.as_ref();
                let items = bodies
                    .and_then(|bodies| bodies.read(&feed.url))
                    .and_then(|body| parse(&body).ok())
                    .map(|listing| listing.items)
                    .unwrap_or_default();
                let fetched_at = bodies.and_then(|bodies| bodies.kept_at(&feed.url));
                Source::of(feed.clone(), items, fetched_at)
            })
            .collect();
        self.relist();
    }

    /// Every feed followed, in order.
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    /// How many items the list shows.
    pub const fn shown_len(&self) -> usize {
        self.shown.len()
    }

    /// The item the list shows at `row`, and the feed it came from.
    pub fn shown(&self, row: usize) -> Option<(&Source, &Item)> {
        let (source, at) = *self.shown.get(row)?;
        let source = self.sources.get(source)?;
        Some((source, source.items.get(at)?))
    }

    /// The row the item `id` of the feed at `url` is shown at, if it is.
    pub fn row_of(&self, url: &str, id: &str) -> Option<usize> {
        (0..self.shown_len()).find(|row| {
            (self.shown(*row)).is_some_and(|(source, item)| item.id == id && source.feed.url == url)
        })
    }

    /// Leaves the items linking to `pages` out of the whole list.
    pub fn hide(&mut self, pages: HashSet<String>) {
        self.hidden = pages;
        self.relist();
    }

    /// The source the list is narrowed to, if it is.
    pub fn filter(&self) -> Option<&Source> {
        self.sources.get(self.filter?)
    }

    /// Whether the item `id` was opened.
    pub fn is_seen(&self, id: &str) -> bool {
        self.seen.is_seen(id)
    }

    /// Every followed feed's address, in order.
    pub fn feed_urls(&self) -> Vec<String> {
        self.sources
            .iter()
            .map(|source| source.feed.url.clone())
            .collect()
    }

    /// Takes what fetching the feed at `url` came to: its listing, or why
    /// not; a feed no longer followed is let go of.
    pub fn take(&mut self, url: &str, fetched: Result<Listing, String>) {
        let Some(source) = self
            .sources
            .iter_mut()
            .find(|source| source.feed.url == url)
        else {
            return;
        };
        match fetched {
            Ok(listing) => {
                source.items = listing.items;
                source.failure = None;
                source.fetched_at = Some(SystemTime::now());
            }
            Err(why) => source.failure = Some(why),
        }
        self.relist();
    }

    /// Narrows the list to the next source, and from the last back to all.
    pub fn step_filter(&mut self) {
        let next = self.filter.map_or(0, |at| at + 1);
        self.filter = (next < self.sources.len()).then_some(next);
        self.relist();
    }

    /// Follows `feed`, last, listing the `items` just fetched for it.
    pub fn add(&mut self, feed: Feed, items: Vec<Item>) {
        self.sources
            .push(Source::of(feed, items, Some(SystemTime::now())));
        self.relist();
    }

    /// Stops following the feed at `url`.
    pub fn remove(&mut self, url: &str) {
        self.sources.retain(|source| source.feed.url != url);
        self.filter = None;
        self.relist();
    }

    /// Remembers the item `id` as opened at `now`.
    ///
    /// # Errors
    ///
    /// What writing the list of opened items refused with; the item is
    /// remembered for the session all the same.
    pub fn mark_seen(&mut self, id: &str, now: Timestamp) -> Result<(), String> {
        self.seen.mark(id, now)
    }

    /// Remembers every item linking to `page` as opened at `now`.
    ///
    /// # Errors
    ///
    /// As [`News::mark_seen`].
    pub fn mark_read(&mut self, page: &str, now: Timestamp) -> Result<(), String> {
        let items = self.sources.iter().flat_map(|source| &source.items);
        let mut marked = Ok(());
        for item in items.filter(|item| item.link == page) {
            marked = marked.and(self.seen.mark(&item.id, now));
        }
        marked
    }

    fn relist(&mut self) {
        let filter = self.filter;
        let sources = self
            .sources
            .iter()
            .enumerate()
            .filter(|(at, _)| filter.is_none_or(|only| only == *at))
            .map(|(at, source)| (at, source.items.as_slice()));
        // Narrowed, the list is one source's alone, with nothing leading it.
        self.shown = listed(sources, Timestamp::now(), |item| {
            filter.is_none() && self.hidden.contains(&item.link)
        });
    }
}

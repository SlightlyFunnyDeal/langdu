//! The news's pick kept on the article it was on, as saves land and feeds
//! are fetched over it.

use bevy_ecs::prelude::Component;

use super::later::ReadLater;
use super::rows::{Row, pinned, row_at, rows_len};
use super::state::News;
use crate::ui::chrome::overlay::Pick;

/// The row in hand as the list was last drawn, which the pick is put back
/// on once the rows have moved.
#[derive(Component, Debug, Default)]
pub struct Held {
    /// Where it was.
    at: usize,
    /// Whether it was the first of the feeds' items.
    is_first_item: bool,
    /// The address of the saved article it was.
    saved: Option<String>,
    /// The feed's item it was and the next of another page, each by its
    /// feed's address and its id.
    items: Vec<(String, String)>,
}

impl Held {
    /// The row `pick` is on.
    pub(super) fn of(news: &News, later: &ReadLater, pick: Pick) -> Self {
        let count = pinned(news, later);
        let saved = match row_at(news, later, pick.at()) {
            Some(Row::Saved(saved)) => Some(saved.url.clone()),
            _ => None,
        };
        let mut below = (pick.at().checked_sub(count).into_iter())
            .flat_map(|row| row..news.shown_len())
            .filter_map(|row| news.shown(row));
        let picked = below.next();
        // Another feed's item for the same page is saved along with it.
        let next = picked.and_then(|(_, picked)| below.find(|(_, item)| item.link != picked.link));
        Self {
            at: pick.at(),
            is_first_item: pick.at() == count,
            saved,
            items: (picked.into_iter().chain(next))
                .map(|(source, item)| (source.feed.url.clone(), item.id.clone()))
                .collect(),
        }
    }

    /// `pick` on the row it was drawn on, wherever that is now: on the next
    /// where that was an item just saved, and where it stands if neither is
    /// listed, or the reader has moved it since.
    ///
    /// The first of the feeds' items is a place rather than an item: it stays
    /// the first as newer ones land, so that a list fetched again from its top
    /// still shows its top.
    pub(super) fn follow(&self, news: &News, later: &ReadLater, pick: Pick) -> Pick {
        let kept = pick.over(rows_len(news, later));
        if pick.at() != self.at {
            return kept;
        }
        let count = pinned(news, later);
        if self.is_first_item {
            return kept.picking(count);
        }
        let saved = (self.saved.as_ref()).and_then(|url| {
            let mut leading = later.items().iter().take(count);
            leading.position(|saved| saved.url == *url)
        });
        let item = || (self.items.iter()).find_map(|(feed, id)| news.row_of(feed, id));
        let row = saved.or_else(|| item().map(|row| count + row));
        row.map_or(kept, |row| kept.picking(row))
    }
}
